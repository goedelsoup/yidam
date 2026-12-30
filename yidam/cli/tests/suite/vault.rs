//! `yidam vault`, end to end, with no network and no shared state.
//!
//! Every test here runs the real binary against a real `file://` vault in a `TempDir`, which
//! is the point: `file://` is a shipped backend rather than a test double, so these exercise
//! the code a corpus on a mounted archive actually runs. Nothing is mocked and nothing is
//! skipped when a server is absent, because no server is involved. The one exception is a
//! loopback listener that answers a redirect, which no `file://` vault gives.
//!
//! **Each test gets its own cache.** `YIDAM_CACHE_DIR` is set per invocation, so no test
//! touches the developer's real cache and no two tests can see each other's artifacts —
//! which matters more than usual here, because the cache is machine-wide by design and
//! `cargo test` runs these in parallel.
//!
//! Assertions are on **exit codes** wherever a command is a gate. `verify` that prints
//! "corrupt" and returns 0 is broken in the way that matters, and prose is checked only where
//! the message itself is the feature — a refusal that does not name what is wrong.

use crate::common::yidam;
use std::path::{Path, PathBuf};

use crate::common;

fn run(dir: &Path, cache: &Path, args: &[&str]) -> common::Run {
    common::Run::of(
        yidam()
            .current_dir(dir)
            .env("YIDAM_CACHE_DIR", cache)
            .args(args),
    )
}

/// A derived repository, optionally with a `[vault.…]` section.
fn repo(config: Option<&str>) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    common::git::git(tmp.path(), &["init", "-q"]);
    std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
    if let Some(c) = config {
        std::fs::write(tmp.path().join(".yidam/config.toml"), c).unwrap();
    }
    tmp
}

fn write(path: &Path, bytes: &[u8]) -> PathBuf {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
    path.to_path_buf()
}

/// Seed a `file://` vault **by hand**, rather than through `yidam` itself.
///
/// Deliberate: if the layout were written by the same code that reads it, the two could
/// agree on something wrong and this suite would never notice. Spelling the key out here
/// makes `sha256/<aa>/<digest>` an assertion rather than an implementation detail.
fn seed_vault(vault: &Path, bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = hex::encode(Sha256::digest(bytes));
    write(
        &vault.join("sha256").join(&digest[..2]).join(&digest),
        bytes,
    );
    digest
}

/// Two vaults, each declaring what it holds — the shape #416 exists for.
fn two_vaults(a: &Path, a_holds: &str, b: &Path, b_holds: &str) -> String {
    format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"anyone reading this corpus\"\n\
         holds = [\"{a_holds}\"]\n\
         [vault.sources]\nurl = \"file://{}\"\naudience = \"the sangha only\"\n\
         holds = [\"{b_holds}\"]\n",
        a.display(),
        b.display()
    )
}

/// Whether a `file://` vault directory holds this digest, at the layout the store writes.
fn holds(vault: &Path, digest: &str) -> bool {
    vault
        .join("sha256")
        .join(&digest[..2])
        .join(digest)
        .is_file()
}

fn vault_config(vault_dir: &Path) -> String {
    format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"the test suite\"\n",
        vault_dir.display()
    )
}

// ── the cache, with no vault involved ────────────────────────────────────────

#[test]
fn put_then_path_round_trips_an_artifact_through_the_cache() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let src = write(&tmp.path().join("doc.pdf"), b"a fetched document");

    let put = run(tmp.path(), &cache, &["vault", "put", src.to_str().unwrap()]);
    let digest = put.ok().stdout.trim().to_string();
    assert_eq!(
        digest.len(),
        64,
        "stdout carries the digest alone: {digest:?}"
    );

    let found = run(tmp.path(), &cache, &["vault", "path", &digest]);
    let at = PathBuf::from(found.ok().stdout.trim());
    assert_eq!(std::fs::read(&at).unwrap(), b"a fetched document");
}

/// `yidam vault path $h || fetch-it` has to work, so an absent artifact is a nonzero exit
/// rather than an empty line.
#[test]
fn path_exits_nonzero_for_an_artifact_the_cache_does_not_hold() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let absent = "0".repeat(64);
    run(tmp.path(), &cache, &["vault", "path", &absent]).refuted();
}

#[test]
fn a_malformed_digest_is_refused_before_anything_is_looked_up() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    for bad in ["nonsense", &"A".repeat(64), &"z".repeat(64)] {
        let r = run(tmp.path(), &cache, &["vault", "path", bad]);
        assert!(r.failed().said().contains("sha256"), "for {bad}");
    }
}

/// The rule from `cmd/vault/mod.rs`: cache-only commands need no repository.
#[test]
fn the_cache_commands_work_outside_a_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let src = write(&tmp.path().join("a.bin"), b"no repository here");

    let digest = run(tmp.path(), &cache, &["vault", "put", src.to_str().unwrap()])
        .ok()
        .stdout
        .trim()
        .to_string();
    run(tmp.path(), &cache, &["vault", "path", &digest]).ok();
    run(tmp.path(), &cache, &["vault", "verify"]).ok();
}

/// …and the other half of that rule: a command that reads the vault config needs one.
#[test]
fn listing_vaults_outside_a_repository_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let r = run(tmp.path(), &cache, &["vault", "list"]);
    assert!(
        r.failed().said().contains("not a yidam repository"),
        "{}",
        r.said()
    );
}

// ── verify ───────────────────────────────────────────────────────────────────

#[test]
fn verify_passes_on_an_intact_cache_and_reports_the_count() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    for (name, body) in [("a", &b"one"[..]), ("b", b"two")] {
        let src = write(&tmp.path().join(name), body);
        run(tmp.path(), &cache, &["vault", "put", src.to_str().unwrap()]).ok();
    }
    let r = run(tmp.path(), &cache, &["vault", "verify"]);
    assert!(r.ok().said().contains("2 artifacts"), "{}", r.said());
}

/// `verify <sha256>` re-hashes that artifact alone, and needs no repository: the cache is all
/// it reads. A digest the cache does not hold is refused, so a typo is not a check of nothing
/// (#2399).
#[test]
fn verify_of_a_digest_checks_that_artifact_alone_outside_a_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let mut digests = Vec::new();
    for (name, body) in [("a", &b"kept whole"[..]), ("b", b"about to rot")] {
        let src = write(&tmp.path().join(name), body);
        let r = run(tmp.path(), &cache, &["vault", "put", src.to_str().unwrap()]);
        digests.push(r.ok().stdout.trim().to_string());
    }
    let rotted = PathBuf::from(
        run(tmp.path(), &cache, &["vault", "path", &digests[1]])
            .ok()
            .stdout
            .trim(),
    );
    std::fs::write(&rotted, b"rotted").unwrap();

    let said = run(tmp.path(), &cache, &["vault", "verify", &digests[0]])
        .ok()
        .said();
    assert!(said.contains("1 artifact at"), "{said}");
    assert!(
        said.contains("All intact."),
        "the rotted one is not asked about: {said}"
    );

    let absent = "0".repeat(64);
    let said = run(tmp.path(), &cache, &["vault", "verify", &absent])
        .failed()
        .said();
    assert!(said.contains("the cache holds no"), "{said}");
}

/// A catalog entry is resolved through the catalog, so that form needs a repository; in one,
/// it re-hashes that entry's cached artifacts and counts the ones not fetched yet.
#[test]
fn verify_of_an_entry_reads_the_catalog_and_counts_what_is_not_cached() {
    let outside = tempfile::tempdir().unwrap();
    let cache = outside.path().join("cache");
    run(outside.path(), &cache, &["vault", "verify", "paper"]).failed();

    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let held = cached(tmp.path(), &cache, b"a paper this machine has");
    entry(tmp.path(), "paper", &held, "");
    entry(tmp.path(), "unfetched", &"1".repeat(64), "");

    let said = run(tmp.path(), &cache, &["vault", "verify", "paper"])
        .ok()
        .said();
    assert!(said.contains("1 artifact at"), "{said}");
    let said = run(tmp.path(), &cache, &["vault", "verify", "unfetched"])
        .ok()
        .said();
    assert!(said.contains("0 artifacts at"), "{said}");
    assert!(said.contains("1 selected not cached"), "{said}");
}

/// The case the whole design exists to make detectable. It must **exit nonzero** — a report
/// that names the corruption and returns 0 is a gate that does not gate.
#[test]
fn verify_exits_nonzero_when_cached_bytes_are_not_what_they_claim() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let src = write(&tmp.path().join("a"), b"original bytes");
    let digest = run(tmp.path(), &cache, &["vault", "put", src.to_str().unwrap()])
        .ok()
        .stdout
        .trim()
        .to_string();

    let at = PathBuf::from(
        run(tmp.path(), &cache, &["vault", "path", &digest])
            .ok()
            .stdout
            .trim(),
    );
    std::fs::write(&at, b"something else entirely").unwrap();

    let r = run(tmp.path(), &cache, &["vault", "verify"]);
    let said = r.failed().said();
    assert!(said.contains("corrupt"), "{said}");
    assert!(said.contains(&digest), "names which artifact: {said}");
    assert!(
        said.contains(
            "1 cached artifact does not match the name it is filed under. `yidam vault pull \
             --verify` fetches a fresh copy if the corpus names it and a vault holds it; \
             `yidam vault gc --damaged --yes` deletes it otherwise. The digest in the corpus \
             is what is authoritative."
        ),
        "{said}"
    );
}

/// The same failing run at a count of two reads in the plural.
#[test]
fn verify_says_two_cached_artifacts_do_not_match_when_two_are_corrupt() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    for name in ["a", "b"] {
        let src = write(&tmp.path().join(name), name.as_bytes());
        let digest = run(tmp.path(), &cache, &["vault", "put", src.to_str().unwrap()])
            .ok()
            .stdout
            .trim()
            .to_string();
        let at = PathBuf::from(
            run(tmp.path(), &cache, &["vault", "path", &digest])
                .ok()
                .stdout
                .trim(),
        );
        std::fs::write(&at, b"something else entirely").unwrap();
    }

    let said = run(tmp.path(), &cache, &["vault", "verify"])
        .failed()
        .said();
    assert!(
        said.contains(
            "2 cached artifacts do not match the name they are filed under. `yidam vault pull \
             --verify` fetches a fresh copy of each the corpus names and a vault holds; `yidam \
             vault gc --damaged --yes` deletes the rest. The digest in the corpus is what is \
             authoritative."
        ),
        "{said}"
    );
}

/// What `verify` prints, whole: nothing cached, then all intact, then the count and each
/// corrupt artifact on stdout with the verdict on stderr and exit 1 (#1643).
#[test]
fn verify_prints_the_count_and_each_corrupt_artifact_whole() {
    let nowhere = tempfile::tempdir().unwrap();
    let cache = nowhere.path().join("cache");
    let at = cache.display();

    let empty = run(nowhere.path(), &cache, &["vault", "verify"]);
    assert_eq!(
        (empty.code, empty.stdout.as_str(), empty.stderr.as_str()),
        (0, format!("Nothing cached at {at}.\n").as_str(), "")
    );

    let intact = cached(nowhere.path(), &cache, b"stays as it was");
    let rotted = cached(nowhere.path(), &cache, b"rots");
    let all = run(nowhere.path(), &cache, &["vault", "verify"]);
    assert_eq!(
        (all.code, all.stdout.as_str(), all.stderr.as_str()),
        (
            0,
            format!("2 artifacts at {at}\nAll intact.\n").as_str(),
            ""
        )
    );

    std::fs::write(
        cache.join("sha256").join(&rotted[..2]).join(&rotted),
        b"something else",
    )
    .unwrap();
    let found = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(b"something else"))
    };
    let bad = run(nowhere.path(), &cache, &["vault", "verify"]);
    assert_eq!(
        (bad.code, bad.stdout, bad.stderr),
        (
            1,
            format!("2 artifacts at {at}\n\ncorrupt  {rotted}\n         hashes to {found}\n"),
            "Error: 1 cached artifact does not match the name it is filed under. `yidam vault \
             pull --verify` fetches a fresh copy if the corpus names it and a vault holds it; \
             `yidam vault gc --damaged --yes` deletes it otherwise. The digest in the corpus \
             is what is authoritative.\n"
                .to_string()
        ),
        "the intact one, {intact}, is not named"
    );
}

/// **A digest filed under another shard is not an artifact (#1898).** `verify` used to count
/// it, never read it, warn that it `disappeared`, and say `All intact.` over a cache holding
/// nothing else. It now counts only what is filed under its own shard and names the misfiled
/// file on a line of its own; the artifacts alone decide the exit.
#[test]
fn verify_names_a_misfiled_digest_and_does_not_count_it() {
    let nowhere = tempfile::tempdir().unwrap();
    let cache = nowhere.path().join("cache");
    let at = cache.display();
    let kept = cached(nowhere.path(), &cache, b"stays filed");
    let moved = cached(nowhere.path(), &cache, b"moves shard");
    let shard = if moved.starts_with("00") { "01" } else { "00" };
    std::fs::create_dir_all(cache.join("sha256").join(shard)).unwrap();
    std::fs::rename(
        cache.join("sha256").join(&moved[..2]).join(&moved),
        cache.join("sha256").join(shard).join(&moved),
    )
    .unwrap();
    // Rotted too: nothing may read it as an artifact and find it intact either.
    std::fs::write(cache.join("sha256").join(shard).join(&moved), b"rotted").unwrap();
    let line = format!(
        "misplaced  sha256/{shard}/{moved}: not filed under its own shard, so not counted as \
         an artifact\n"
    );

    let r = run(nowhere.path(), &cache, &["vault", "verify"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (
            0,
            format!("1 artifact at {at}\nAll intact.\n\n{line}").as_str(),
            ""
        ),
        "only {kept} is an artifact"
    );

    std::fs::remove_file(cache.join("sha256").join(&kept[..2]).join(&kept)).unwrap();
    let r = run(nowhere.path(), &cache, &["vault", "verify"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (0, format!("0 artifacts at {at}\n\n{line}").as_str(), "")
    );
}

/// **A file named for a digest plus a space is not an artifact (#1928).** `parse` trims, so
/// the listing used to read `<digest> ` as `<digest>`: `verify` counted it and warned that it
/// `disappeared`, `gc` listed it at 0 bytes, and `gc --yes` failed to remove it and exited 1.
/// Now `verify` names it on a line of its own as it names a misplaced file, and `gc` passes
/// over it as it passes over one, leaving it where it is.
#[test]
fn a_digest_named_with_a_trailing_space_is_not_an_artifact_to_verify_or_gc() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let at = cache.display();
    let kept = cached(tmp.path(), &cache, b"filed under its name");
    let spaced = cached(tmp.path(), &cache, b"filed under its name ");
    let rel = format!("sha256/{}/{spaced} ", &spaced[..2]);
    std::fs::rename(
        cache.join("sha256").join(&spaced[..2]).join(&spaced),
        cache.join(&rel),
    )
    .unwrap();
    let line = format!(
        "misnamed   \"{rel}\": not named exactly for a digest, so not counted as an artifact\n"
    );

    let r = run(tmp.path(), &cache, &["vault", "verify"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (
            0,
            format!("1 artifact at {at}\nAll intact.\n\n{line}").as_str(),
            ""
        ),
        "only {kept} is an artifact"
    );

    let r = run(tmp.path(), &cache, &["vault", "gc"]);
    assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{}", r.stdout);
    assert!(
        r.stdout.contains("1 unreferenced, 20 bytes"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains(&format!("{kept}  20 bytes")),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains(&spaced), "{}", r.stdout);

    let r = run(tmp.path(), &cache, &["vault", "gc", "--yes"]);
    assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{}", r.stdout);
    assert!(
        r.stdout.contains("Removed 1 artifact(s), 20 bytes."),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains(&spaced), "{}", r.stdout);

    let r = run(tmp.path(), &cache, &["vault", "verify"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (0, format!("0 artifacts at {at}\n\n{line}").as_str(), "")
    );
    assert_eq!(
        std::fs::read(cache.join(&rel)).unwrap(),
        b"filed under its name ",
        "neither command touched the misnamed file"
    );
}

// ── a file:// vault ──────────────────────────────────────────────────────────

#[test]
fn get_fetches_from_the_vault_when_the_cache_misses_and_caches_it() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"an artifact only the vault has");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");

    // Not in the cache to begin with.
    run(tmp.path(), &cache, &["vault", "path", &digest]).refuted();

    let got = run(tmp.path(), &cache, &["vault", "get", &digest]);
    let at = PathBuf::from(got.ok().stdout.trim());
    assert_eq!(
        std::fs::read(&at).unwrap(),
        b"an artifact only the vault has"
    );

    // …and now it is, so a second get needs no vault at all.
    run(tmp.path(), &cache, &["vault", "path", &digest]).ok();
}

#[test]
fn get_writes_a_named_copy_with_out() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"pearl 2009");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");

    let dest = tmp.path().join("sub/dir/pearl-2009.pdf");
    run(
        tmp.path(),
        &cache,
        &["vault", "get", &digest, "--out", dest.to_str().unwrap()],
    )
    .ok();
    assert_eq!(std::fs::read(&dest).unwrap(), b"pearl 2009");
}

/// An artifact this machine already holds needs no repository to be read from, so `get`
/// asks the cache before it looks for one.
#[test]
fn get_of_a_cached_artifact_needs_no_repository() {
    let nowhere = tempfile::tempdir().unwrap();
    let cache = nowhere.path().join("cache");
    // The cache files an artifact where a `file://` vault does.
    let digest = seed_vault(&cache, b"already here");

    let got = run(nowhere.path(), &cache, &["vault", "get", &digest]);
    let at = PathBuf::from(got.ok().stdout.trim());
    assert_eq!(std::fs::read(&at).unwrap(), b"already here");
    assert_eq!(got.stderr, "");
}

/// A store that hands back bytes which are not the digest asked for is exactly what content
/// addressing exists to catch. Nothing may be cached, because a cached artifact is one a
/// later command will trust without re-checking.
#[test]
fn a_vault_returning_the_wrong_bytes_is_refused_and_nothing_is_cached() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"the right bytes");
    // Rewrite the store's copy underneath the name it is filed under.
    let planted = vault.path().join("sha256").join(&digest[..2]).join(&digest);
    std::fs::write(&planted, b"the WRONG bytes").unwrap();

    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");

    let r = run(tmp.path(), &cache, &["vault", "get", &digest]);
    let said = r.failed().said();
    assert!(said.contains("not"), "{said}");
    assert!(said.contains(&digest), "names what was asked for: {said}");
    run(tmp.path(), &cache, &["vault", "path", &digest]).failed();
    assert_no_incoming(&cache, &digest, "a get refused for wrong bytes");
}

#[test]
fn get_says_where_it_looked_when_neither_the_cache_nor_the_vault_has_it() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let absent = "1".repeat(64);

    let r = run(tmp.path(), &cache, &["vault", "get", &absent]);
    let said = r.failed().said();
    assert!(said.contains("cache"), "{said}");
    assert!(said.contains("default"), "names the vault it asked: {said}");
}

/// `vault get` shows one line of what each vault answered, so where a redirect points and the
/// region S3 names are both on it. S3 sends the redirect with a `Location` or without.
#[cfg(feature = "vault-s3")]
#[test]
fn get_from_a_bucket_in_another_region_names_the_region() {
    use std::io::{Read, Write};
    for (location, said) in [
        ("", "HTTP 301 Moved Permanently; the store says"),
        (
            "location: http://127.0.0.1:9/x?a=b\r\n",
            "a redirect to http://127.0.0.1:9, which is not followed; the store says",
        ),
    ] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let mut sock = sock.unwrap();
                // A `HEAD` has no body, so the blank line ends the request.
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut buf) {
                        Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                        _ => break,
                    }
                }
                let answer = format!(
                    "HTTP/1.1 301 Moved Permanently\r\n{location}\
                     x-amz-bucket-region: eu-west-1\r\ncontent-length: 0\r\n\
                     connection: close\r\n\r\n"
                );
                let _ = sock.write_all(answer.as_bytes());
            }
        });
        let tmp = repo(Some(&format!(
            "[vault.default]\nurl = \"s3://bucket\"\nendpoint = \"{endpoint}\"\n\
             audience = \"Anyone who can read this corpus.\"\n"
        )));
        let got = common::Run::of(
            yidam()
                .current_dir(tmp.path())
                .env("YIDAM_CACHE_DIR", tmp.path().join("cache"))
                .env("YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID", "AKIDEXAMPLE")
                .env("YIDAM_VAULT_DEFAULT_SECRET_ACCESS_KEY", "secret")
                .args(["vault", "get", &"4".repeat(64)]),
        );
        let text = got.failed().said();
        assert!(text.contains(said), "{text}");
        assert!(text.contains("in region `eu-west-1`"), "{text}");
    }
}

#[test]
fn get_without_a_configured_vault_says_there_is_nowhere_to_look() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let r = run(tmp.path(), &cache, &["vault", "get", &"2".repeat(64)]);
    assert!(
        r.failed().said().contains("declares no vault"),
        "{}",
        r.said()
    );
}

// ── configuration ────────────────────────────────────────────────────────────

/// A corpus with no vault is every corpus until somebody configures one. It is not an error
/// and `list` must not treat it as one.
#[test]
fn listing_with_no_vault_configured_succeeds_and_shows_the_shape() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let r = run(tmp.path(), &cache, &["vault", "list"]);
    let said = r.ok().said();
    assert!(said.contains("No vault configured"), "{said}");
    assert!(said.contains("[vault.default]"), "shows the shape: {said}");
}

#[test]
fn listing_a_configured_vault_shows_its_audience() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let said = run(tmp.path(), &cache, &["vault", "list"]).ok().said();
    assert!(said.contains("the test suite"), "{said}");
}

/// **A vault among several that claims nothing is refused**, rather than made the catch-all
/// for whatever the others did not take. Routing by default is how a licensed document
/// reaches the store meant for public output without anybody deciding it should.
#[test]
fn a_second_vault_that_claims_nothing_is_refused_rather_than_made_a_catch_all() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let config = format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"everyone\"\n\
         [vault.sources]\nurl = \"file://{}\"\naudience = \"the sangha\"\n\
         holds = [\"catalog\"]\n",
        a.path().display(),
        b.path().display()
    );
    let tmp = repo(Some(&config));
    let cache = tmp.path().join("cache");

    let said = run(tmp.path(), &cache, &["vault", "list"]).failed().said();
    assert!(said.contains("`default`"), "names the silent one: {said}");
    assert!(said.contains("catch-all"), "says why: {said}");
}

/// One kind, two stores, and nothing that could pick between them.
#[test]
fn a_kind_claimed_by_two_vaults_is_refused_naming_both() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "catalog", b.path(), "catalog")));
    let cache = tmp.path().join("cache");
    let said = run(tmp.path(), &cache, &["vault", "list"]).failed().said();
    assert!(said.contains("`catalog`"), "{said}");
    assert!(
        said.contains("`default`") && said.contains("`sources`"),
        "{said}"
    );
}

#[test]
fn a_vault_that_does_not_say_who_can_read_it_is_refused() {
    let vault = tempfile::tempdir().unwrap();
    let config = format!(
        "[vault.default]\nurl = \"file://{}\"\n",
        vault.path().display()
    );
    let tmp = repo(Some(&config));
    let cache = tmp.path().join("cache");
    let said = run(tmp.path(), &cache, &["vault", "list"]).failed().said();
    assert!(said.contains("audience"), "{said}");
}

/// An `s3://` vault with no credentials in the environment is a *configuration* state, not a
/// broken build. `list` reports it and still succeeds — the declaration is legitimate and it
/// is the environment that is incomplete — and the message names the variables to set.
#[test]
fn an_s3_vault_without_credentials_is_reported_and_names_what_to_set() {
    let config = "[vault.default]\nurl = \"s3://bucket/prefix\"\naudience = \"the sangha\"\n";
    let tmp = repo(Some(config));
    let cache = tmp.path().join("cache");
    let said = run(tmp.path(), &cache, &["vault", "list"]).ok().said();
    assert!(said.contains("no credentials"), "{said}");
    assert!(
        said.contains("YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID"),
        "names what to set: {said}"
    );

    // A command that actually needs the store fails rather than reporting.
    run(tmp.path(), &cache, &["vault", "get", &"3".repeat(64)]).failed();
}

// ── push, and the guard that comes with it ───────────────────────────────────

/// A catalog entry naming one artifact, with whatever the test needs to say about it.
fn entry(tmp: &Path, name: &str, digest: &str, extra: &str) {
    let dir = tmp.join(".yidam/catalog");
    std::fs::create_dir_all(&dir).unwrap();
    write(
        &dir.join(format!("{name}.md")),
        format!(
            "---\nname: {name}\ndescription: A source.\ntype: paper\n\
             artifacts:\n  - sha256: {digest}\n{extra}---\n\nBody.\n"
        )
        .as_bytes(),
    );
}

fn cached(tmp: &Path, cache: &Path, body: &[u8]) -> String {
    let src = write(&tmp.join(format!("src-{}", body.len())), body);
    let (o, e, c) = {
        let r = run(tmp, cache, &["vault", "put", src.to_str().unwrap()]);
        (r.stdout.clone(), r.stderr.clone(), r.code)
    };
    assert_eq!(c, 0, "{o}{e}");
    o.trim().to_string()
}

/// **The default is refusal.** A record that says nothing about redistribution is not a
/// licence, and the first push anybody runs must not become one.
#[test]
fn a_record_that_does_not_license_redistribution_is_not_pushed() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a licensed paper");
    entry(tmp.path(), "paper", &digest, "");

    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("1 refused"), "{said}");
    assert!(said.contains("does not say"), "{said}");
    // Nothing reached the store.
    assert!(!vault.path().join("sha256").exists(), "nothing may be sent");
}

#[test]
fn an_explicit_licence_is_what_sends_it() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"an open-access paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("1 sent"), "{said}");
    let at = vault.path().join("sha256").join(&digest[..2]).join(&digest);
    assert_eq!(std::fs::read(&at).unwrap(), b"an open-access paper");
}

/// **The load-bearing guard.** A declared-private path refuses a push the licence would
/// otherwise have allowed. The two questions are independent and an artifact clears both.
#[test]
fn a_private_path_refuses_a_push_the_licence_would_have_allowed() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"embargoed material");
    entry(tmp.path(), "secret", &digest, "    redistributable: true\n");
    write(
        &tmp.path().join(".yidam/private-paths"),
        b"# nothing here may be published\n.yidam/catalog\n",
    );

    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("1 refused"), "{said}");
    assert!(said.contains("private-paths"), "{said}");
    assert!(said.contains("outlives the access"), "says why: {said}");
    assert!(!vault.path().join("sha256").exists(), "nothing may be sent");
}

/// `--artifact` narrows what is pushed. A digest with no record has no `redistributable` and
/// no path to check, so allowing it would be a hole in the guard shaped like a flag.
#[test]
fn artifact_cannot_push_something_the_corpus_does_not_record() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"unrecorded bytes");

    let said = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--artifact", &digest],
    )
    .failed()
    .said();
    assert!(said.contains("no catalog entry names"), "{said}");
    assert!(!vault.path().join("sha256").exists(), "nothing may be sent");
}

/// `--artifact` takes an entry as well as a digest (#2399), and sends that entry's bytes and
/// nobody else's. A name that matches no entry is refused, so a typo never pushes nothing
/// and calls it a success.
#[test]
fn artifact_names_an_entry_by_slug_and_refuses_a_typo() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let wanted = cached(tmp.path(), &cache, b"the paper asked for");
    let other = cached(tmp.path(), &cache, b"a paper nobody asked for");
    entry(tmp.path(), "wanted", &wanted, "    redistributable: true\n");
    entry(tmp.path(), "other", &other, "    redistributable: true\n");

    let said = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--artifact", "wnated"],
    )
    .failed()
    .said();
    assert!(said.contains("\"wnated\""), "{said}");
    assert!(!vault.path().join("sha256").exists(), "nothing may be sent");

    let said = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--artifact", "wanted"],
    )
    .ok()
    .said();
    assert!(said.contains("1 sent"), "{said}");
    let at = |d: &str| vault.path().join("sha256").join(&d[..2]).join(d);
    assert!(at(&wanted).exists(), "the entry asked for is sent");
    assert!(!at(&other).exists(), "no other entry is");
}

/// `vault: none` is a route to the local cache. It is refused as a route rather than as a
/// licensing problem, because those need different things from the reader.
#[test]
fn vault_none_is_refused_as_a_route() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"local only");
    entry(
        tmp.path(),
        "local",
        &digest,
        "    vault: none\n    redistributable: true\n",
    );
    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("local cache"), "{said}");
    assert!(!vault.path().join("sha256").exists());
}

/// A push refusal quotes the destination's own audience, so the reader learns what they were
/// about to publish to rather than only that something was blocked.
#[test]
fn a_refusal_names_the_audience_of_the_store_it_declined_to_send_to() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"x");
    entry(tmp.path(), "paper", &digest, "");
    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("the test suite"), "{said}");
}

/// A fresh clone has recorded artifacts and none of the bytes. That is normal, not a failure,
/// and `push` must not go red on it.
#[test]
fn a_push_from_a_clone_that_has_fetched_nothing_is_not_a_failure() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = "9".repeat(64);
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");
    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("1 not cached"), "{said}");
}

/// **A push names each artifact it sent, whole** (#1955). Beside the `1 sent` count, the walk
/// prints one line per artifact: two spaces, `sent`, the full digest, and the catalog file that
/// names it in parentheses.
#[test]
fn a_push_prints_one_sent_line_per_artifact() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"an open-access paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let r = run(tmp.path(), &cache, &["vault", "push"]);
    let said = r.ok().said();
    assert!(
        r.stdout
            .lines()
            .any(|l| l == format!("  sent {digest} (.yidam/catalog/paper.md)")),
        "{said}"
    );
}

/// **A push that the narrowing leaves nothing to do says so** (#1955). `--vault default` over a
/// record that routes to the other store plans nothing, and the run prints `Nothing to push.`
/// as its whole stdout and exits 0.
#[test]
fn a_push_narrowed_to_a_store_nothing_routes_to_says_nothing_to_push() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "index",
        priv_.path(),
        "catalog",
    )));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper only the sangha has");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let r = run(tmp.path(), &cache, &["vault", "push", "--vault", "default"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (0, "Nothing to push.\n", ""),
    );
}

/// **`push` over a repository that declares no vault is refused** (#1955). With no store to
/// send to, the run exits 2 with that one sentence on stderr and prints nothing on stdout.
#[test]
fn push_with_no_vault_declared_is_refused() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");

    let r = run(tmp.path(), &cache, &["vault", "push"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (
            2,
            "",
            "Error: this repository declares no vault — `yidam vault list` shows the shape.\n"
        ),
    );
}

/// **`pull` over a repository that declares no vault is refused** (#1955). The same sentence as
/// `push`, from the other route: exit 2, an empty stdout, that one line on stderr.
#[test]
fn pull_with_no_vault_declared_is_refused() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");

    let r = run(tmp.path(), &cache, &["vault", "pull"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (
            2,
            "",
            "Error: this repository declares no vault — `yidam vault list` shows the shape.\n"
        ),
    );
}

/// **`push --index` over a repository that declares no vault is refused** (#1955). The derived
/// route words the refusal itself: exit 2, an empty stdout, the same one line on stderr.
#[test]
fn push_index_with_no_vault_declared_is_refused() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");

    let r = run(tmp.path(), &cache, &["vault", "push", "--index"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (
            2,
            "",
            "Error: this repository declares no vault — `yidam vault list` shows the shape.\n"
        ),
    );
}

/// **The abort path states what it did.** A push that stops part-way has stored what it sent
/// and skipped nothing, and a re-run continues from there — but until #830 the summary line
/// that counts it sat below the loop, so an early return jumped over it and a caller saw a
/// bare failure. The failure here is a store that cannot be written to, which is a different
/// cause from the connection reset that prompted this and takes the same path out.
#[test]
fn a_push_that_aborts_part_way_still_says_how_far_it_got() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let first = cached(tmp.path(), &cache, b"the one that lands");
    let second = cached(tmp.path(), &cache, b"the one the store refuses");
    assert_ne!(
        &first[..2],
        &second[..2],
        "the test blocks one shard and needs the other to stay writable"
    );
    entry(tmp.path(), "a-first", &first, "    redistributable: true\n");
    entry(
        tmp.path(),
        "z-second",
        &second,
        "    redistributable: true\n",
    );

    // A regular file where the second artifact's shard directory must go. `FileStore::put`
    // creates that directory, so the first artifact is stored and the second cannot be.
    let shards = vault.path().join("sha256");
    std::fs::create_dir_all(&shards).unwrap();
    std::fs::write(shards.join(&second[..2]), b"not a directory").unwrap();

    let r = run(tmp.path(), &cache, &["vault", "push"]);
    let said = r.failed().said();
    assert!(
        said.contains("1 sent"),
        "the summary must survive the abort: {said}"
    );
    assert!(said.contains("resumable"), "{said}");
    assert!(
        said.contains("`yidam vault push` again"),
        "the message must say what continues it: {said}"
    );
    // The claim the message makes is true: what was sent is in the store.
    assert!(holds(vault.path(), &first), "the first artifact landed");
}

// ── pull and status ──────────────────────────────────────────────────────────

#[test]
fn pull_fetches_what_the_corpus_names_and_the_cache_lacks() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"a paper the vault has");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "paper", &digest, "");

    run(tmp.path(), &cache, &["vault", "pull"]).ok();
    run(tmp.path(), &cache, &["vault", "path", &digest]).ok();
}

/// One entry can be pulled without the corpus (#2399): the others stay uncached.
#[test]
fn pull_of_one_entry_fetches_that_entry_and_nothing_else() {
    let vault = tempfile::tempdir().unwrap();
    let wanted = seed_vault(vault.path(), b"the paper asked for");
    let other = seed_vault(vault.path(), b"a paper nobody asked for");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "wanted", &wanted, "");
    entry(tmp.path(), "other", &other, "");

    run(tmp.path(), &cache, &["vault", "pull", "wanted"]).ok();
    run(tmp.path(), &cache, &["vault", "path", &wanted]).ok();
    run(tmp.path(), &cache, &["vault", "path", &other]).failed();

    let said = run(tmp.path(), &cache, &["vault", "status", "other"])
        .ok()
        .said();
    assert!(said.contains(&other[..8]), "{said}");
    assert!(
        !said.contains(&wanted[..8]),
        "status is narrowed too: {said}"
    );
}

/// A selection names catalog artifacts; `--index` sends what this repository computed. Asked
/// together, they are refused rather than one silently ignored.
#[test]
fn a_selection_beside_a_derived_artifact_is_refused() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    for args in [
        &["vault", "pull", "paper", "--index"][..],
        &["vault", "push", "--artifact", "paper", "--bundle"][..],
    ] {
        let said = run(tmp.path(), &cache, args).failed().said();
        assert!(said.contains("Run the two separately"), "{args:?}: {said}");
    }
}

/// A committed `file:vault` names a store inside the repository, so a copy of the
/// repository pulls from the copy's own store (#2148). The original is emptied first: a
/// pull that still read it would pass here on the original's path and fail anywhere else.
#[test]
fn a_repository_relative_vault_travels_with_every_copy() {
    let tmp = repo(Some(
        "[vault.default]\nurl = \"file:vault\"\naudience = \"the test suite\"\n",
    ));
    let digest = seed_vault(&tmp.path().join("vault"), b"a paper inside the repository");
    entry(tmp.path(), "paper", &digest, "");

    let elsewhere = tempfile::tempdir().unwrap();
    let copy = elsewhere.path().join("copy");
    common::copy_tree(tmp.path(), &copy);
    std::fs::remove_dir_all(tmp.path().join("vault")).unwrap();

    let cache = elsewhere.path().join("cache");
    let sub = copy.join(".yidam/catalog");
    run(&sub, &cache, &["vault", "pull"]).ok();
    run(&copy, &cache, &["vault", "path", &digest]).ok();
    let listed = run(&copy, &cache, &["vault", "list"]).ok().said();
    assert!(
        listed.contains("copy/vault"),
        "lists where it resolved: {listed}"
    );
}

/// **`pull --verify` replaces a damaged cached copy from its store (#2192).** A plain pull
/// counts the damaged copy as held and fetches nothing. With the flag, the copy is re-hashed,
/// named on stderr, and fetched again, so `verify` and `materialize` pass after it.
#[test]
fn pull_verify_replaces_a_damaged_copy_a_plain_pull_keeps() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"a paper the vault has");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "paper", &digest, "");
    run(tmp.path(), &cache, &["vault", "pull"]).ok();
    let filed = cache.join("sha256").join(&digest[..2]).join(&digest);
    std::fs::write(&filed, b"not the paper").unwrap();
    let found = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"not the paper"));

    let plain = run(tmp.path(), &cache, &["vault", "pull"]);
    plain.ok();
    assert!(
        plain.stdout.contains("0 fetched; 1 already cached"),
        "{}",
        plain.said()
    );
    run(tmp.path(), &cache, &["vault", "verify"]).refuted();

    let r = run(tmp.path(), &cache, &["vault", "pull", "--verify"]);
    r.ok();
    assert!(
        r.stderr.contains(&format!(
            "damaged  {digest} (.yidam/catalog/paper.md)\n         hashes to \
             {found}; fetching a fresh copy"
        )),
        "{}",
        r.said()
    );
    assert!(
        has_line(
            &r.stdout,
            &format!("fetched {digest} from `default` (.yidam/catalog/paper.md)")
        ),
        "{}",
        r.said()
    );
    assert!(
        r.stdout.contains(
            "1 artifact named by the corpus; 1 fetched; 0 already cached; 0 unavailable; \
             1 damaged, 1 replaced"
        ),
        "{}",
        r.said()
    );
    assert_eq!(std::fs::read(&filed).unwrap(), b"a paper the vault has");
    run(tmp.path(), &cache, &["vault", "verify"]).ok();
}

/// `--verify` is for the catalog pull; a derived pull re-hashes its cached copy already.
#[test]
fn pull_verify_with_a_derived_artifact_is_refused() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let said = run(
        tmp.path(),
        &cache,
        &["vault", "pull", "--verify", "--index"],
    )
    .failed()
    .said();
    assert!(
        said.contains("use `--verify` without `--index`, `--embeddings` or `--bundle`"),
        "{said}"
    );
}

/// **`gc --damaged` deletes a damaged copy no vault can replace, and nothing else (#2198).**
/// The copy is recorded `vault: none`, so `pull --verify` cannot fetch it again. `verify`
/// names `gc --damaged` for it. Without `--yes` the run lists it and deletes nothing. With
/// it, the damaged copy goes and the intact orphan beside it stays.
#[test]
fn gc_damaged_deletes_a_kept_local_damaged_copy_and_keeps_the_orphan() {
    let (tmp, cache, digest) = kept_local(Some(b"a local paper"));
    let orphan = cached(tmp.path(), &cache, b"an orphan nothing names");
    let filed = cache.join("sha256").join(&digest[..2]).join(&digest);
    let orphan_at = cache.join("sha256").join(&orphan[..2]).join(&orphan);
    std::fs::write(&filed, b"not the paper").unwrap();
    let found = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"not the paper"));

    let said = run(tmp.path(), &cache, &["vault", "verify"])
        .failed()
        .said();
    assert!(
        said.contains("`yidam vault gc --damaged --yes` deletes it otherwise"),
        "{said}"
    );

    let r = run(tmp.path(), &cache, &["vault", "gc", "--damaged"]);
    r.ok();
    assert!(
        r.stdout
            .contains("  2 cached artifacts re-hashed\n  1 damaged, "),
        "{}",
        r.said()
    );
    assert!(
        has_line(
            &r.stdout,
            &format!("  {digest}  13 bytes, named by this repository")
        ),
        "{}",
        r.said()
    );
    assert!(
        has_line(&r.stdout, &format!("    hashes to {found}")),
        "{}",
        r.said()
    );
    assert!(
        has_line(
            &r.stdout,
            "Nothing was deleted. `yidam vault gc --damaged --yes` deletes the above."
        ),
        "{}",
        r.said()
    );
    assert!(!r.stdout.contains(&orphan), "{}", r.said());
    assert!(filed.is_file());

    let r = run(tmp.path(), &cache, &["vault", "gc", "--damaged", "--yes"]);
    r.ok();
    assert!(
        has_line(&r.stdout, "Removed 1 damaged artifact(s), 13 bytes."),
        "{}",
        r.said()
    );
    assert!(!filed.exists());
    assert!(orphan_at.is_file());
}

/// An artifact the corpus names and nowhere holds is a real problem — a reader following a
/// citation cannot get the document — so `pull` exits nonzero rather than reporting quietly.
#[test]
fn pull_exits_nonzero_when_something_named_is_nowhere() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "paper", &"4".repeat(64), "");
    let said = run(tmp.path(), &cache, &["vault", "pull"]).failed().said();
    assert!(said.contains("1 unavailable"), "{said}");
}

/// Whether `text` has a line that is exactly `line`.
fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

/// **A pull says, per artifact, what it fetched and what the vault lacked (#1797).** The
/// fetched line goes to stdout and the absent one to stderr, each naming the record it is for.
#[test]
fn a_pull_says_what_it_fetched_and_what_the_vault_does_not_hold() {
    let vault = tempfile::tempdir().unwrap();
    let here = seed_vault(vault.path(), b"a paper the vault has");
    let gone = "7".repeat(64);
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "paper", &here, "");
    entry(tmp.path(), "gone", &gone, "");

    let r = run(tmp.path(), &cache, &["vault", "pull"]);
    r.failed();
    assert!(
        has_line(
            &r.stdout,
            &format!("fetched {here} from `default` (.yidam/catalog/paper.md)")
        ),
        "{}",
        r.said()
    );
    assert!(
        has_line(
            &r.stderr,
            &format!("{gone} is not in `default` (.yidam/catalog/gone.md)")
        ),
        "{}",
        r.said()
    );
    run(tmp.path(), &cache, &["vault", "path", &here]).ok();
}

/// **A store that answers with the wrong bytes fails the pull, and nothing is cached (#1797).**
/// The object in the directory vault is overwritten after it was stored, so the store still
/// says it has the digest and hands back something else.
#[test]
fn a_pull_from_a_vault_that_returns_the_wrong_bytes_fails_and_caches_nothing() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"what the corpus records");
    std::fs::write(
        vault.path().join("sha256").join(&digest[..2]).join(&digest),
        b"what the store hands back",
    )
    .unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "paper", &digest, "");

    let r = run(tmp.path(), &cache, &["vault", "pull"]);
    r.failed();
    let said = r.said();
    assert!(
        said.contains(&format!(
            "vault `default` returned bytes that are not {digest} for .yidam/catalog/paper.md."
        )),
        "{said}"
    );
    // A cause under the pull's own error, so anyhow indents each of its lines (#1784).
    assert!(has_line(&said, "      Nothing was cached."), "{said}");
    // The walk stopped there: no fetched line, and a summary that counts nothing fetched
    // before the error that says how far the pull got (#1784).
    assert!(!said.contains("fetched "), "{said}");
    assert!(
        has_line(
            &r.stdout,
            "1 artifact named by the corpus; 0 fetched; 0 already cached; 0 unavailable"
        ),
        "{said}"
    );
    assert!(
        has_line(
            &r.stderr,
            "Error: vault pull stopped with 0 of 1 artifact fetched. The run is resumable: \
             `yidam vault pull` again fetches only what the cache still lacks."
        ),
        "{said}"
    );
    run(tmp.path(), &cache, &["vault", "path", &digest]).failed();
    assert_no_incoming(&cache, &digest, "a pull refused for wrong bytes");
}

// ── a fetch that fails leaves no staged file (#1889) ─────────────────────────

/// The names in the cache's shard directory for this digest, sorted; none if it is absent.
fn shard_names(cache: &Path, digest: &str) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(cache.join("sha256").join(&digest[..2])) else {
        return Vec::new();
    };
    let mut names: Vec<String> = dir
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A fetch stages the artifact as `<digest>.incoming` beside where it is filed. `gc` does not
/// sweep that name, so a fetch that fails must not leave it.
fn assert_no_incoming(cache: &Path, digest: &str, after: &str) {
    let names = shard_names(cache, digest);
    assert!(
        !names.contains(&format!("{digest}.incoming")),
        "{after} left {digest}.incoming in the cache: {names:?}"
    );
}

/// A directory where the cached object goes, so the fetch's last step, the rename into place,
/// fails after the download and the digest check have succeeded.
fn block_the_object(cache: &Path, digest: &str) {
    std::fs::create_dir_all(cache.join("sha256").join(&digest[..2]).join(digest)).unwrap();
}

#[test]
fn a_get_that_cannot_file_what_it_fetched_leaves_no_incoming() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"seven b");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    block_the_object(&cache, &digest);

    let said = run(tmp.path(), &cache, &["vault", "get", &digest])
        .failed()
        .said();
    assert!(
        said.contains("into place"),
        "the rename's own error: {said}"
    );
    assert_no_incoming(&cache, &digest, "a get whose rename failed");
}

#[test]
fn a_pull_that_cannot_file_what_it_fetched_leaves_no_incoming() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"seven b");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "paper", &digest, "");
    block_the_object(&cache, &digest);

    let said = run(tmp.path(), &cache, &["vault", "pull"]).failed().said();
    assert!(
        said.contains("into place"),
        "the rename's own error: {said}"
    );
    assert_no_incoming(&cache, &digest, "a pull whose rename failed");
}

/// A store object that cannot be read fails the fetch before anything is staged, so a staged
/// file an earlier run left there is the one the fetch would otherwise leave standing.
#[cfg(unix)]
#[test]
fn a_get_whose_store_object_cannot_be_read_leaves_no_incoming() {
    use std::os::unix::fs::PermissionsExt;
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"cannot be read");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    write(
        &cache
            .join("sha256")
            .join(&digest[..2])
            .join(format!("{digest}.incoming")),
        b"an earlier run's",
    );
    let unreadable = vault.path().join("sha256").join(&digest[..2]).join(&digest);
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();

    let r = run(tmp.path(), &cache, &["vault", "get", &digest]);
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o644)).unwrap();
    let said = r.failed().said();
    assert!(said.contains("Permission denied"), "{said}");
    assert_no_incoming(
        &cache,
        &digest,
        "a get whose store object could not be read",
    );
}

/// **An aborted pull says how far it got and that a second run resumes it (#1784)**, as an
/// aborted push does. The first artifact lands, the second's stored object cannot be read, and
/// the third is in the other vault, behind the failure. The summary counts what was fetched
/// before it, the error says what continues it and which record it stopped at, and the store's
/// own error is kept under it.
#[cfg(unix)]
#[test]
fn an_aborted_pull_says_how_far_it_got_and_that_a_second_run_resumes_it() {
    use std::os::unix::fs::PermissionsExt;
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = seed_vault(pub_.path(), b"the first, which lands");
    let second = seed_vault(pub_.path(), b"the second, which cannot be read");
    let third = seed_vault(priv_.path(), b"the third, in the other vault");
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "a-first", &first, "");
    entry(tmp.path(), "b-second", &second, "");
    entry(tmp.path(), "c-third", &third, "    vault: sources\n");
    let unreadable = pub_.path().join("sha256").join(&second[..2]).join(&second);
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();

    let r = run(tmp.path(), &cache, &["vault", "pull"]);
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o644)).unwrap();
    let said = r.failed().said();
    assert!(
        has_line(
            &r.stdout,
            &format!("fetched {first} from `default` (.yidam/catalog/a-first.md)")
        ),
        "{said}"
    );
    assert!(
        has_line(
            &r.stdout,
            "3 artifacts named by the corpus; 1 fetched; 0 already cached; 0 unavailable"
        ),
        "{said}"
    );
    assert!(
        has_line(
            &r.stderr,
            "Error: vault pull stopped with 1 of 3 artifacts fetched. The run is resumable: \
             `yidam vault pull` again fetches only what the cache still lacks."
        ),
        "{said}"
    );
    assert!(
        has_line(
            &r.stderr,
            &format!("    0: fetching {second} from `default` (.yidam/catalog/b-second.md)")
        ),
        "{said}"
    );
    assert!(said.contains("Permission denied"), "{said}");

    // The claim the message makes is true: a second run fetches only what the cache lacks.
    let again = run(tmp.path(), &cache, &["vault", "pull"]);
    assert!(
        has_line(
            &again.ok().stdout,
            "3 artifacts named by the corpus; 2 fetched; 1 already cached; 0 unavailable"
        ),
        "{}",
        again.said()
    );
    assert!(
        !has_line(
            &again.stdout,
            &format!("fetched {first} from `default` (.yidam/catalog/a-first.md)")
        ),
        "{}",
        again.said()
    );
}

#[test]
fn status_says_where_each_named_artifact_is() {
    let vault = tempfile::tempdir().unwrap();
    let digest = seed_vault(vault.path(), b"in the vault only");
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(tmp.path(), "paper", &digest, "");

    let said = run(tmp.path(), &cache, &["vault", "status"]).ok().said();
    assert!(said.contains(&digest), "{said}");
    assert!(said.contains('-'), "not cached: {said}");

    let said = run(tmp.path(), &cache, &["vault", "status", "--remote"])
        .ok()
        .said();
    assert!(said.contains("stored"), "the vault has it: {said}");
}

/// `status` is the one command that re-hashes rather than trusting the cache, so a rotted
/// artifact is reported — and it exits nonzero, because a wrong local copy is a real defect.
#[test]
fn status_exits_nonzero_when_a_cached_artifact_is_not_what_the_corpus_records() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"original");
    entry(tmp.path(), "paper", &digest, "");

    let at = PathBuf::from(
        run(tmp.path(), &cache, &["vault", "path", &digest])
            .ok()
            .stdout
            .trim(),
    );
    std::fs::write(&at, b"rotted").unwrap();

    let said = run(tmp.path(), &cache, &["vault", "status"])
        .failed()
        .said();
    assert!(said.contains("CORRUPT"), "{said}");
}

/// A corpus with one `vault: none` record, its cache, and that record's digest. The two vaults
/// are declared so the record is kept local by its own word, not for want of a store.
fn kept_local(body: Option<&[u8]>) -> (tempfile::TempDir, PathBuf, String) {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    let digest = match body {
        Some(b) => cached(tmp.path(), &cache, b),
        None => "6".repeat(64),
    };
    entry(tmp.path(), "local", &digest, "    vault: none\n");
    (tmp, cache, digest)
}

/// The status row for `digest`, with its leading indent trimmed.
fn row(said: &str, digest: &str) -> String {
    said.lines()
        .find(|l| l.contains(digest))
        .unwrap_or_else(|| panic!("no row names {digest}: {said}"))
        .trim_start()
        .to_string()
}

/// **The cache is the only copy of a `vault: none` artifact, so status asks it (#1822).**
/// Before, the kept-local row was printed from the plan alone and said nothing of the cache.
#[test]
fn status_says_a_kept_local_artifact_the_cache_holds_is_cached() {
    let (tmp, cache, digest) = kept_local(Some(b"kept here and nowhere else"));
    let said = run(tmp.path(), &cache, &["vault", "status"]).ok().said();
    assert!(said.contains("kept local (`vault: none`)"), "{said}");
    assert!(row(&said, &digest).starts_with("cached "), "{said}");
}

/// One the cache lacks is shown absent, the way a routed row shows it. Whether that alone
/// should fail status is not decided here, so the exit is what it was.
#[test]
fn status_says_a_kept_local_artifact_the_cache_lacks_is_absent() {
    let (tmp, cache, digest) = kept_local(None);
    let said = run(tmp.path(), &cache, &["vault", "status"]).ok().said();
    assert!(row(&said, &digest).starts_with("- "), "{said}");
}

/// Rotted bytes under a `vault: none` digest are the only copy rotted, so they are judged as a
/// routed row's are: `CORRUPT`, and a nonzero exit.
#[test]
fn status_exits_nonzero_when_a_kept_local_artifact_is_not_what_the_corpus_records() {
    let (tmp, cache, digest) = kept_local(Some(b"original"));
    let at = PathBuf::from(
        run(tmp.path(), &cache, &["vault", "path", &digest])
            .ok()
            .stdout
            .trim(),
    );
    std::fs::write(&at, b"rotted").unwrap();

    let said = run(tmp.path(), &cache, &["vault", "status"])
        .refuted()
        .said();
    assert!(row(&said, &digest).starts_with("CORRUPT "), "{said}");
    assert!(
        said.contains("1 cached artifact does not match the digest the corpus records."),
        "{said}"
    );
}

/// **A `vault: none` artifact the cache holds is already cached, not unavailable (#1782).**
/// `vault: none` is a route to the local cache, and the cache has it. Before, the pull counted
/// it unavailable and exited 1, so a corpus with one such record could never pull cleanly.
#[test]
fn a_pull_counts_a_kept_local_artifact_the_cache_holds_as_already_cached() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"kept here and nowhere else");
    entry(tmp.path(), "local", &digest, "    vault: none\n");

    let r = run(tmp.path(), &cache, &["vault", "pull"]);
    r.ok();
    assert!(
        r.stdout
            .contains("1 artifact named by the corpus; 0 fetched; 1 already cached; 0 unavailable"),
        "{}",
        r.said()
    );
    assert!(!r.stdout.contains("fetched "), "{}", r.said());
    // The route is said as it is said for an uncached one: it is true either way.
    assert!(
        r.stderr.contains(&format!(
            "kept local (`vault: none`): {digest} — the local cache and nowhere else"
        )),
        "{}",
        r.said()
    );
    assert!(!pub_.path().join("sha256").exists(), "no store is written");
    assert!(!priv_.path().join("sha256").exists(), "no store is written");
    run(tmp.path(), &cache, &["vault", "path", &digest]).ok();
}

/// One the cache lacks has no store to come from, so it is unavailable and fails the pull.
#[test]
fn a_pull_counts_a_kept_local_artifact_the_cache_lacks_as_unavailable() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    let digest = "5".repeat(64);
    entry(tmp.path(), "local", &digest, "    vault: none\n");

    let r = run(tmp.path(), &cache, &["vault", "pull"]);
    r.failed();
    assert!(
        r.stdout
            .contains("1 artifact named by the corpus; 0 fetched; 0 already cached; 1 unavailable"),
        "{}",
        r.said()
    );
    assert!(
        r.stderr.contains(&format!(
            "kept local (`vault: none`): {digest} — the local cache and nowhere else"
        )),
        "{}",
        r.said()
    );
    assert!(!pub_.path().join("sha256").exists(), "no store is written");
    assert!(!priv_.path().join("sha256").exists(), "no store is written");
}

// ── named vaults, plural (#416) ──────────────────────────────────────────────

/// **The load-bearing test of this phase.** A licensed document routes to the store whose
/// audience is the sangha, and the store meant for public output never sees it.
#[test]
fn a_catalog_artifact_reaches_the_vault_that_holds_catalogs_and_no_other() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "index",
        priv_.path(),
        "catalog",
    )));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a licensed paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("1 sent"), "{said}");
    assert!(holds(priv_.path(), &digest), "must reach `sources`: {said}");
    assert!(
        !holds(pub_.path(), &digest),
        "must never reach the public store: {said}"
    );
}

/// **`--vault` narrows and never re-routes.** Naming the public store does not move a record
/// routed to the private one into it — that is an edit to the record, in a commit.
#[test]
fn the_vault_flag_narrows_and_never_re_routes() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "index",
        priv_.path(),
        "catalog",
    )));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a licensed paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let said = run(tmp.path(), &cache, &["vault", "push", "--vault", "default"])
        .ok()
        .said();
    assert!(
        !holds(pub_.path(), &digest),
        "a flag is not a route: {said}"
    );
    assert!(!holds(priv_.path(), &digest), "and it did narrow: {said}");

    // Naming the store the record actually routes to does send it.
    run(tmp.path(), &cache, &["vault", "push", "--vault", "sources"]).ok();
    assert!(holds(priv_.path(), &digest));
}

#[test]
fn the_vault_flag_refuses_a_name_nothing_declares() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "index", b.path(), "catalog")));
    let cache = tmp.path().join("cache");
    let said = run(tmp.path(), &cache, &["vault", "push", "--vault", "archive"])
        .failed()
        .said();
    assert!(said.contains("--vault archive"), "{said}");
    assert!(said.contains("does not create a route"), "{said}");
}

/// A record's own `vault:` outranks the route its kind would take. Specific beats general.
#[test]
fn a_records_own_vault_overrides_the_route_its_kind_would_take() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "index",
        priv_.path(),
        "catalog",
    )));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"an openly licensed dataset");
    entry(
        tmp.path(),
        "dataset",
        &digest,
        "    vault: default\n    redistributable: true\n",
    );

    run(tmp.path(), &cache, &["vault", "push"]).ok();
    assert!(holds(pub_.path(), &digest), "the record's own route wins");
    assert!(!holds(priv_.path(), &digest));
}

/// A kind nobody claims is reported at the artifact, with the remedy — and nothing moves.
#[test]
fn an_artifact_whose_kind_no_vault_claims_is_stranded_rather_than_sent_somewhere() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "index", b.path(), "bundle")));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper with nowhere to go");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("no vault holds `catalog`"), "{said}");
    assert!(said.contains("1 refused"), "{said}");
    assert!(
        !holds(a.path(), &digest) && !holds(b.path(), &digest),
        "{said}"
    );
}

/// **Stores are opened lazily.** A vault this machine cannot open must not stop a push to one
/// it can — that is the situation `--vault` was added for, and it has to hold without the flag
/// too, because a CI runner does not want to name its own store on every invocation.
#[test]
fn a_vault_with_nothing_routed_to_it_is_never_opened() {
    let good = tempfile::tempdir().unwrap();
    // `file://relative` is a host, not a path, and `open` refuses it. Declared but unusable.
    let config = format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"anyone\"\nholds = [\"catalog\"]\n\
         [vault.broken]\nurl = \"file://nowhere/x\"\naudience = \"nobody\"\nholds = [\"index\"]\n",
        good.path().display()
    );
    let tmp = repo(Some(&config));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(holds(good.path(), &digest), "{said}");
}

/// A refusal names the audience of the store it declined to send to, per store — with several
/// vaults that is the only way to tell which boundary held.
#[test]
fn a_refusal_is_grouped_under_the_audience_of_the_store_it_was_headed_for() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "index",
        priv_.path(),
        "catalog",
    )));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"unlicensed");
    entry(tmp.path(), "paper", &digest, "");

    let said = run(tmp.path(), &cache, &["vault", "push"]).ok().said();
    assert!(said.contains("sources — the sangha only"), "{said}");
    assert!(said.contains("does not say"), "{said}");
    assert!(
        !said.contains("anyone reading this corpus"),
        "the wrong audience: {said}"
    );
}

#[test]
fn list_shows_every_vault_with_what_it_holds_and_who_reads_it() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "index", b.path(), "catalog")));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");

    let said = run(tmp.path(), &cache, &["vault", "list"]).ok().said();
    assert!(said.contains("anyone reading this corpus"), "{said}");
    assert!(said.contains("the sangha only"), "{said}");
    assert!(said.contains("index"), "{said}");
    assert!(said.contains("1 artifact the corpus names"), "{said}");
}

/// What `list` prints, whole: each vault's block in name order, a store that opened and one
/// that did not with its reason under it, and the cache (#1643).
#[test]
fn list_prints_each_vault_block_and_the_cache_line_whole() {
    let a = tempfile::tempdir().unwrap();
    let config = format!(
        "[vault.sources]\nurl = \"file://relative/dir\"\naudience = \"the sangha only\"\n\
         holds = [\"index\"]\n\
         [vault.default]\nurl = \"file://{}\"\naudience = \"anyone reading this corpus\"\n\
         holds = [\"catalog\"]\n",
        a.path().display()
    );
    let tmp = repo(Some(&config));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "");

    let r = run(tmp.path(), &cache, &["vault", "list"]);
    assert_eq!(
        (r.code, r.stdout, r.stderr),
        (
            0,
            format!(
                "default\n\
                 \x20 url       file://{}\n\
                 \x20 audience  anyone reading this corpus\n\
                 \x20 holds     catalog\n\
                 \x20 routed    1 artifact the corpus names\n\
                 \x20 store     ready\n\
                 \n\
                 sources\n\
                 \x20 url       file://relative/dir\n\
                 \x20 audience  the sangha only\n\
                 \x20 holds     index\n\
                 \x20 routed    0 artifacts the corpus names\n\
                 \x20 store     unusable — vault url \"file://relative/dir\" is not an absolute \
                 path.\n\
                 \x20           A `file://` url takes three slashes and an absolute path — \
                 `file:///mnt/archive/yidam`. What follows two slashes is a host, and a vault \
                 cannot live on one. A directory inside the repository takes no slashes, \
                 `file:vault`.\n\
                 \n\
                 \x20 cache     {}\n",
                a.path().display(),
                cache.display()
            ),
            String::new()
        )
    );
}

/// With no vault declared, `list` prints the shape of one, whole, and succeeds (#1643).
#[test]
fn list_with_no_vault_prints_the_shape_of_one_whole() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let r = run(tmp.path(), &cache, &["vault", "list"]);
    assert_eq!(
        (r.code, r.stdout, r.stderr),
        (
            0,
            format!(
                "No vault configured.\n\
                 \n\
                 \x20 Artifacts are kept in the local cache at {} and go nowhere else.\n\
                 \x20 Declare a store in `.yidam/config.toml` to keep them somewhere durable:\n\
                 \n\
                 \x20   [vault.default]\n\
                 \x20   url      = \"file:///mnt/archive/yidam\"\n\
                 \x20   audience = \"Who can read this store, and why that is acceptable.\"\n\
                 \n\
                 \x20 A second vault declares `holds` — one of catalog, index, embeddings, \
                 bundle — and so does the first.\n",
                cache.display()
            ),
            String::new()
        )
    );
}

#[test]
fn status_groups_what_the_corpus_names_by_the_store_it_goes_to() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "index", b.path(), "catalog")));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");
    seed_vault(b.path(), b"a paper");

    let said = run(tmp.path(), &cache, &["vault", "status", "--remote"])
        .ok()
        .said();
    assert!(said.contains("sources — the sangha only"), "{said}");
    assert!(said.contains("stored"), "{said}");
}

/// **A narrowed status that finds nothing does not say the corpus is empty** (#1823). The
/// corpus names an artifact routed to `sources`; narrowed to `default`, nothing is in scope,
/// and the sentence says so in the words the summary line uses for a narrowed run.
#[test]
fn a_narrowed_status_over_a_record_routed_elsewhere_says_nothing_routes_to_that_vault() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "index", b.path(), "catalog")));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper only the sangha reads");
    entry(tmp.path(), "paper", &digest, "");

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "status", "--vault", "default"],
    );
    r.ok();
    assert_eq!(
        r.stdout, "No artifact the corpus names is routed to `default`.\n",
        "{}",
        r.stderr
    );
}

/// A `vault: none` record routes to no store, so a status narrowed to one finds nothing in
/// scope — and the corpus still names it, so the sentence must not say otherwise (#1823).
#[test]
fn a_narrowed_status_over_a_kept_local_record_says_nothing_routes_to_that_vault() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "catalog", b.path(), "index")));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"kept here and nowhere else");
    entry(tmp.path(), "local", &digest, "    vault: none\n");

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "status", "--vault", "default"],
    );
    r.ok();
    assert_eq!(
        r.stdout, "No artifact the corpus names is routed to `default`.\n",
        "{}",
        r.stderr
    );
}

/// Un-narrowed, an empty plan does mean the corpus names nothing, and says exactly that.
#[test]
fn status_over_a_corpus_that_names_nothing_says_so() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "index", b.path(), "catalog")));
    let cache = tmp.path().join("cache");

    let r = run(tmp.path(), &cache, &["vault", "status"]);
    r.ok();
    assert_eq!(r.stdout, "The corpus names no artifacts.\n", "{}", r.stderr);
}

/// **`status --remote` over a repository that declares no vault is refused** (#1949). With no
/// store to ask, the flag has nothing to mean: the run exits 2 with that one sentence on stderr
/// and prints nothing on stdout.
#[test]
fn status_remote_with_no_vault_declared_is_refused() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");

    let r = run(tmp.path(), &cache, &["vault", "status", "--remote"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (
            2,
            "",
            "Error: `--remote` needs a vault, and this repository declares none.\n"
        ),
    );
}

/// The last line of a status counts what it looked at, with its plural, in the words of the
/// scope it was asked about — the corpus, or the one vault `--vault` narrowed it to.
#[test]
fn status_ends_with_how_many_artifacts_it_looked_at() {
    let vault = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&vault_config(vault.path())));
    let cache = tmp.path().join("cache");
    entry(
        tmp.path(),
        "one",
        &cached(tmp.path(), &cache, b"the first"),
        "",
    );

    let r = run(tmp.path(), &cache, &["vault", "status"]);
    assert_eq!(
        r.ok().stdout.lines().last(),
        Some("1 artifact named by the corpus"),
        "{}",
        r.said()
    );

    entry(
        tmp.path(),
        "two",
        &cached(tmp.path(), &cache, b"the second"),
        "",
    );
    let r = run(tmp.path(), &cache, &["vault", "status"]);
    assert_eq!(
        r.ok().stdout.lines().last(),
        Some("2 artifacts named by the corpus"),
        "{}",
        r.said()
    );

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "status", "--vault", "default"],
    );
    assert_eq!(
        r.ok().stdout.lines().last(),
        Some("2 artifacts routed to `default`"),
        "{}",
        r.said()
    );
}

/// **A store that cannot be opened fails the status, under its own heading, and no total is
/// printed** — a count beneath a store nobody asked would read as a finished run. The url's
/// scheme is one no build understands, so the open is refused before anything is contacted.
#[test]
fn a_remote_status_over_a_store_that_cannot_be_opened_fails_without_a_total() {
    let tmp = repo(Some(
        "[vault.default]\nurl = \"ftp://example.invalid/vault\"\n\
         audience = \"the test suite\"\n",
    ));
    let cache = tmp.path().join("cache");
    entry(
        tmp.path(),
        "paper",
        &cached(tmp.path(), &cache, b"a paper"),
        "",
    );

    let r = run(tmp.path(), &cache, &["vault", "status", "--remote"]);
    r.failed();
    assert!(
        r.stderr.contains(
            "vault url \"ftp://example.invalid/vault\" has no scheme this build understands."
        ),
        "{}",
        r.said()
    );
    assert!(
        has_line(&r.stdout, "default — the test suite"),
        "{}",
        r.said()
    );
    assert!(
        !r.stdout.contains("named by the corpus"),
        "no total after a failed open: {}",
        r.said()
    );
}

/// `pull --vault` touches only that store, so a corpus can fetch what one runner can reach.
#[test]
fn pull_can_be_narrowed_to_one_store() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "index",
        priv_.path(),
        "catalog",
    )));
    let cache = tmp.path().join("cache");
    let digest = seed_vault(priv_.path(), b"a paper only the sangha has");
    entry(tmp.path(), "paper", &digest, "");

    // Narrowed to the store the record does not route to: nothing is in scope at all.
    let said = run(tmp.path(), &cache, &["vault", "pull", "--vault", "default"])
        .ok()
        .said();
    assert!(said.contains("Nothing to pull"), "{said}");

    run(tmp.path(), &cache, &["vault", "pull", "--vault", "sources"]).ok();
    assert_eq!(
        run(tmp.path(), &cache, &["vault", "path", &digest])
            .ok()
            .code,
        0
    );
}

/// **The isolation warning.** Two vaults on the same account is legal — a corpus may own two
/// buckets — and it is also exactly what a half-finished setup looks like: somebody declared
/// `sources`, exported nothing for it, and it is quietly running on the account meant for
/// public output. The two are indistinguishable from outside, so `doctor` reports the shape.
///
/// Behind `vault-s3` because a build without the transport has no credentials to compare, and
/// would report a clean bill for a setup this exists to question.
#[cfg(feature = "vault-s3")]
#[test]
fn doctor_says_when_two_vaults_are_running_on_one_account() {
    let config = "[vault.default]\nurl = \"s3://public/yidam\"\naudience = \"anyone\"\n\
                  holds = [\"index\"]\n\
                  [vault.sources]\nurl = \"s3://licensed/yidam\"\naudience = \"the sangha\"\n\
                  holds = [\"catalog\"]\n";
    let tmp = repo(Some(config));
    let cache = tmp.path().join("cache");

    let doctor = |pairs: &[(&str, &str)]| -> String {
        let mut c = yidam();
        c.current_dir(tmp.path())
            .env("YIDAM_CACHE_DIR", &cache)
            .arg("doctor");
        for (k, v) in pairs {
            c.env(k, v);
        }
        let out = c.output().expect("running yidam doctor");
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };

    let shared = doctor(&[
        ("YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID", "AKIA_ONE"),
        ("YIDAM_VAULT_DEFAULT_SECRET_ACCESS_KEY", "s"),
        ("YIDAM_VAULT_SOURCES_ACCESS_KEY_ID", "AKIA_ONE"),
        ("YIDAM_VAULT_SOURCES_SECRET_ACCESS_KEY", "s"),
    ]);
    assert!(
        shared.contains("same credentials"),
        "one account, two vaults: {shared}"
    );
    assert!(
        shared.contains("`default`") && shared.contains("`sources`"),
        "names both: {shared}"
    );
    // The key id identifies the account and is never printed — a report gets pasted into
    // issues, and naming it there helps nobody.
    assert!(!shared.contains("AKIA_ONE"), "must not print it: {shared}");

    let separate = doctor(&[
        ("YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID", "AKIA_ONE"),
        ("YIDAM_VAULT_DEFAULT_SECRET_ACCESS_KEY", "s"),
        ("YIDAM_VAULT_SOURCES_ACCESS_KEY_ID", "AKIA_TWO"),
        ("YIDAM_VAULT_SOURCES_SECRET_ACCESS_KEY", "s"),
    ]);
    assert!(
        !separate.contains("same credentials"),
        "properly isolated, so nothing to say: {separate}"
    );
}

/// `doctor` says where each vault's credentials come from (#1234). With a role, keys and an
/// ambient fallback all possible, "has credentials" no longer says which ones a vault signs
/// with, and that is the first thing to know when a pod's push gets a 403. No STS call is made:
/// the token file is checked and not exchanged, and `doctor` stays offline.
#[cfg(feature = "vault-s3")]
#[test]
fn doctor_names_each_vaults_credential_source_and_compares_roles() {
    let config = "[vault.default]\nurl = \"s3://public/yidam\"\naudience = \"anyone\"\n\
                  holds = [\"index\"]\n\
                  [vault.sources]\nurl = \"s3://licensed/yidam\"\naudience = \"the sangha\"\n\
                  holds = [\"catalog\"]\n";
    let tmp = repo(Some(config));
    let cache = tmp.path().join("cache");
    let token = tmp.path().join("token");
    write(&token, b"eyJ.token");
    let token = token.to_string_lossy().to_string();

    let doctor = |pairs: &[(&str, &str)]| -> String {
        let mut c = yidam();
        c.current_dir(tmp.path())
            .env("YIDAM_CACHE_DIR", &cache)
            // An STS that answers nothing: reaching it would fail the run, not pass it.
            .env("AWS_ENDPOINT_URL_STS", "http://127.0.0.1:9")
            .arg("doctor");
        for k in [
            "AWS_ACCESS_KEY_ID",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_SESSION_TOKEN",
        ] {
            c.env_remove(k);
        }
        for (k, v) in pairs {
            c.env(k, v);
        }
        let out = c.output().expect("running yidam doctor");
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };

    let said = doctor(&[
        ("AWS_ROLE_ARN", "arn:aws:iam::1:role/pod"),
        ("AWS_WEB_IDENTITY_TOKEN_FILE", &token),
        ("YIDAM_VAULT_SOURCES_ACCESS_KEY_ID", "AKIA_TWO"),
        ("YIDAM_VAULT_SOURCES_SECRET_ACCESS_KEY", "s"),
    ]);
    assert!(
        said.contains("`default` web identity via AWS_ROLE_ARN"),
        "{said}"
    );
    assert!(
        said.contains("`sources` YIDAM_VAULT_SOURCES_ACCESS_KEY_ID"),
        "{said}"
    );
    assert!(!said.contains("same credentials"), "{said}");

    // Two vaults assuming one role are one principal, though each lease's key id differs.
    let shared = doctor(&[
        ("AWS_ROLE_ARN", "arn:aws:iam::1:role/pod"),
        ("AWS_WEB_IDENTITY_TOKEN_FILE", &token),
        ("YIDAM_VAULT_SOURCES_ROLE_ARN", "arn:aws:iam::1:role/pod"),
        ("YIDAM_VAULT_SOURCES_WEB_IDENTITY_TOKEN_FILE", &token),
    ]);
    assert!(shared.contains("same credentials"), "{shared}");
    assert!(
        !shared.contains("role/pod"),
        "the role is compared, not printed: {shared}"
    );
}

// ── the artifacts this repository computes (#417) ────────────────────────────

/// A built index in a working tree, as `yidam index build` would leave it.
fn index_at(root: &Path, arrow: &[u8]) {
    write(&root.join(".yidam/index/corpus.arrow"), arrow);
    write(
        &root.join(".yidam/index/meta.json"),
        br#"{"indexed_commit":"abc123","model_name":"BAAI/bge-small-en-v1.5"}"#,
    );
}

fn derived_config(vault_dir: &Path) -> String {
    format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"the test suite\"\n",
        vault_dir.display()
    )
}

/// **The phase's payoff, end to end.** One repository builds an index and pushes it; a second,
/// which has never seen one, pulls it from the vault and ends up with the same bytes on disk.
/// The lock file is the only thing that travels through git.
#[test]
fn an_index_pushed_from_one_repository_arrives_in_another_that_never_built_one() {
    let store = tempfile::tempdir().unwrap();
    let builder = repo(Some(&derived_config(store.path())));
    let cache_a = builder.path().join("cache");
    index_at(builder.path(), b"the vectors, such as they are");

    let said = run(builder.path(), &cache_a, &["vault", "push", "--index"])
        .ok()
        .said();
    assert!(said.contains("sent index"), "{said}");
    assert!(said.contains("index.lock"), "says to commit it: {said}");

    // The lock is what a clone would carry.
    let lock = std::fs::read_to_string(builder.path().join(".yidam/index.lock")).unwrap();
    assert!(lock.contains("[index]"), "{lock}");
    assert!(
        lock.contains("vault = \"default\""),
        "names the store: {lock}"
    );

    // A second repository: same config, same lock, no index, and its own empty cache.
    let consumer = repo(Some(&derived_config(store.path())));
    let cache_b = consumer.path().join("cache");
    write(&consumer.path().join(".yidam/index.lock"), lock.as_bytes());
    assert!(!consumer.path().join(".yidam/index/corpus.arrow").exists());

    let said = run(consumer.path(), &cache_b, &["vault", "pull", "--index"])
        .ok()
        .said();
    assert!(said.contains(".yidam/index"), "{said}");
    assert_eq!(
        std::fs::read(consumer.path().join(".yidam/index/corpus.arrow")).unwrap(),
        b"the vectors, such as they are"
    );
    assert!(consumer.path().join(".yidam/index/meta.json").is_file());
}

/// **An index pull says what it unpacked and where (#1797):** one line naming the kind, the
/// digest the lock records, and the directory it landed in.
#[test]
fn an_index_pull_says_which_digest_it_unpacked_and_where() {
    let store = tempfile::tempdir().unwrap();
    let builder = repo(Some(&derived_config(store.path())));
    index_at(builder.path(), b"vectors to say where they went");
    run(
        builder.path(),
        &builder.path().join("cache"),
        &["vault", "push", "--index"],
    )
    .ok();
    let lock = std::fs::read_to_string(builder.path().join(".yidam/index.lock")).unwrap();
    let hash = lock
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|w| w.len() == 64)
        .unwrap_or_else(|| panic!("no digest in the lock: {lock}"))
        .to_string();

    let consumer = repo(Some(&derived_config(store.path())));
    write(&consumer.path().join(".yidam/index.lock"), lock.as_bytes());
    let r = run(
        consumer.path(),
        &consumer.path().join("cache"),
        &["vault", "pull", "--index"],
    );
    r.ok();
    assert!(
        has_line(&r.stdout, &format!("index {hash} → .yidam/index")),
        "{}",
        r.said()
    );
}

/// **An aborted derived pull says about each kind behind the failure what a clean run says of
/// it (#1784)**, as an aborted derived push does (#1734). The lock records an index whose
/// stored object cannot be read, and no embeddings: the embeddings line a pull of them alone
/// prints is printed behind the index's error too.
#[cfg(unix)]
#[test]
fn an_aborted_derived_pull_still_says_what_the_lock_does_not_record() {
    use std::os::unix::fs::PermissionsExt;
    let store = tempfile::tempdir().unwrap();
    let builder = repo(Some(&derived_config(store.path())));
    index_at(builder.path(), b"vectors whose object cannot be read");
    run(
        builder.path(),
        &builder.path().join("cache"),
        &["vault", "push", "--index"],
    )
    .ok();
    let lock = std::fs::read_to_string(builder.path().join(".yidam/index.lock")).unwrap();
    let hash = lock
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|w| w.len() == 64)
        .unwrap_or_else(|| panic!("no digest in the lock: {lock}"))
        .to_string();
    let consumer = repo(Some(&derived_config(store.path())));
    let cache = consumer.path().join("cache");
    write(&consumer.path().join(".yidam/index.lock"), lock.as_bytes());
    let unreadable = store.path().join("sha256").join(&hash[..2]).join(&hash);
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();

    let unrecorded = "/.yidam/index.lock names no embeddings — `yidam vault push --embeddings` \
                      on a machine that has one records it.";
    let says_unrecorded = |r: &common::Run| r.stderr.lines().any(|l| l.ends_with(unrecorded));
    let alone = run(consumer.path(), &cache, &["vault", "pull", "--embeddings"]);
    let aborted = run(
        consumer.path(),
        &cache,
        &["vault", "pull", "--index", "--embeddings"],
    );
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o644)).unwrap();

    assert!(says_unrecorded(alone.failed()), "{}", alone.said());
    let said = aborted.failed().said();
    assert!(says_unrecorded(&aborted), "{said}");
    assert!(
        said.contains("Permission denied"),
        "the index's error is kept: {said}"
    );
    assert!(!consumer.path().join(".yidam/index/corpus.arrow").exists());
}

/// **The leak this phase would otherwise open.** An index re-encodes the text of every node it
/// walked, so a private corpus directory makes the index private — and no catalog record
/// exists for the guard to read.
#[test]
fn an_index_over_a_private_corpus_directory_is_refused_and_nothing_is_uploaded() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors of private nodes");
    write(
        &tmp.path().join(".yidam/corpus/dossier/target.md"),
        b"---\nname: target\n---\n\nWhat we found.\n",
    );
    write(
        &tmp.path().join(".yidam/private-paths"),
        b"# worked lines of attack\n.yidam/corpus/dossier\n",
    );

    let said = run(tmp.path(), &cache, &["vault", "push", "--index"])
        .failed()
        .said();
    assert!(said.contains("refused"), "{said}");
    assert!(said.contains("dossier"), "names the path: {said}");
    assert!(
        said.contains("outlives the access"),
        "gives the reason: {said}"
    );
    assert!(
        !store.path().join("sha256").exists(),
        "nothing may reach the store"
    );
    assert!(
        !tmp.path().join(".yidam/index.lock").exists(),
        "and nothing may be recorded"
    );
}

/// **A bundle carries every role's files but the dot-named, and the vector index (#2666).**
/// Declared after the bundle was built, each used to go to the store with exit 0, and the release
/// gate asks the same list. `.yidam/catalog` reaches a bundle as index rows.
#[test]
fn a_bundle_is_not_pushed_or_released_over_any_private_directory_it_packs() {
    for dir in ["corpus", "catalog", "skills", "decisions", "roles", "index"] {
        let store = tempfile::tempdir().unwrap();
        let tmp = repo(Some(&derived_config(store.path())));
        let cache = tmp.path().join("cache");
        write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");
        let declared = format!(".yidam/{dir}/held");
        write(&tmp.path().join(&declared).join("x.md"), b"embargoed");
        let gate = ["policy", "gate", "disclose/derived", "--kind", "bundle"];
        // Nothing declared, both let it through, so the refusals below are the declaration's.
        run(tmp.path(), &cache, &gate).ok();
        write(
            &tmp.path().join(".yidam/private-paths"),
            format!("{declared}/\n").as_bytes(),
        );

        let pushed = run(tmp.path(), &cache, &["vault", "push", "--bundle"]);
        let released = run(tmp.path(), &cache, &gate);
        pushed.failed();
        released.failed();
        for said in [pushed.said(), released.said()] {
            assert!(said.contains("refuse"), "{dir}: {said}");
            assert!(said.contains(&format!("`{declared}`")), "{dir}: {said}");
        }
        assert!(!store.path().join("sha256").exists(), "{dir} was sent");
        assert!(!tmp.path().join(".yidam/index.lock").exists(), "{dir}");
    }
}

/// An index and an embedding set hold the corpus's text in their own directory, and a corpus may
/// declare only that one (#2666). Each used to be sent, while `index push` refused.
#[test]
fn an_index_or_embedding_set_declared_private_itself_is_not_pushed() {
    for kind in ["index", "embeddings"] {
        let store = tempfile::tempdir().unwrap();
        let tmp = repo(Some(&derived_config(store.path())));
        let cache = tmp.path().join("cache");
        index_at(tmp.path(), b"vectors");
        write(&tmp.path().join(".yidam/embeddings/note/a.json"), b"{}");
        let declare = |dir: &str| {
            write(
                &tmp.path().join(".yidam/private-paths"),
                format!(".yidam/{dir}/\n").as_bytes(),
            )
        };
        let push = ["vault", "push", &format!("--{kind}")];
        let gate = ["policy", "gate", "disclose/derived", "--kind", kind];

        declare(kind);
        let pushed = run(tmp.path(), &cache, &push);
        let asked = run(tmp.path(), &cache, &gate);
        pushed.failed();
        asked.failed();
        for said in [pushed.said(), asked.said()] {
            assert!(said.contains("refuse"), "{kind}: {said}");
            assert!(said.contains(&format!("`.yidam/{kind}`")), "{kind}: {said}");
        }
        assert!(!store.path().join("sha256").exists(), "{kind} was sent");
        assert!(!tmp.path().join(".yidam/index.lock").exists(), "{kind}");

        // The other one's directory is not what this is made of.
        declare(if kind == "index" {
            "embeddings"
        } else {
            "index"
        });
        run(tmp.path(), &cache, &gate).ok();
        run(tmp.path(), &cache, &push).ok();
        assert!(store.path().join("sha256").exists(), "{kind} was not sent");
    }
}

/// A corpus may declare the bundle's own file and nothing it is built from (#2677). The push
/// sends that file, so it is refused; an export writes a new one and is not.
#[test]
fn a_bundle_declared_private_itself_is_not_pushed() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");
    write(
        &tmp.path().join(".yidam/private-paths"),
        b".yidam/bundle.yiz\n",
    );

    let pushed = run(tmp.path(), &cache, &["vault", "push", "--bundle"]);
    let asked = run(
        tmp.path(),
        &cache,
        &["policy", "gate", "disclose/derived", "--kind", "bundle"],
    );
    pushed.failed();
    asked.failed();
    for said in [pushed.said(), asked.said()] {
        assert!(said.contains("refuse"), "{said}");
        assert!(said.contains("`.yidam/bundle.yiz`"), "{said}");
    }
    assert!(!store.path().join("sha256").exists(), "it was sent");
    assert!(!tmp.path().join(".yidam/index.lock").exists());

    run(tmp.path(), &cache, &["export", "--format", "bundle"]).ok();
}

/// The same declaration on a checkout that holds no bundle, which is where `release.yml` asks
/// (#2720). Each command refuses and says why it counts with no file there. Nothing else that
/// is declared before it holds anything refuses, and neither does another artifact's gate.
#[test]
fn a_bundle_declared_private_is_refused_before_it_is_built() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let src = tmp.path();
    write(&src.join(".yidam/publishable"), b"");
    write(
        &src.join(".yidam/corpus/site/dam.yml"),
        b"class: site\nlabel: Dam\n",
    );
    // What the scaffold ignores, so that no clone holds a bundle.
    write(&src.join(".gitignore"), b"cache/\n.yidam/bundle.yiz\n");
    common::git::init(src, "t@example.org", "t");

    // Declare one line, commit it, and clone it as a release job does.
    let checkout = |line: &str| {
        write(&src.join(".yidam/private-paths"), line.as_bytes());
        common::git::git(src, &["add", "-A"]);
        common::git::git(
            src,
            &["commit", "-q", "--no-gpg-sign", "-m", "genesis: dams"],
        );
        let at = tempfile::tempdir().unwrap();
        let to = at.path().join("c");
        common::git::git(src, &["clone", "-q", ".", to.to_str().unwrap()]);
        assert!(!to.join(".yidam/bundle.yiz").exists());
        (at, to)
    };
    let gate = |kind| ["policy", "gate", "disclose/derived", "--kind", kind];
    let push = ["vault", "push", "--bundle"];
    let dry = ["vault", "push", "--bundle", "--dry-run"];

    for line in [".yidam/bundle.yiz\n", "./.yidam//bundle.yiz/\n"] {
        let (_at, c) = checkout(line);
        let cache = c.join("cache");
        let asked: [&[&str]; 3] = [&gate("bundle"), &dry, &push];
        for args in asked {
            let r = run(&c, &cache, args);
            assert_eq!(r.code, 1, "{args:?} over {line:?}: {}", r.said());
            for part in ["`.yidam/bundle.yiz` is declared private", "before the file"] {
                assert!(r.said().contains(part), "{args:?}: {}", r.said());
            }
        }
        run(&c, &cache, &gate("index")).ok();
        run(&c, &cache, &gate("embeddings")).ok();
        assert!(!store.path().join("sha256").exists(), "it was sent");
        assert!(!c.join(".yidam/index.lock").exists());
    }

    for line in ["# nothing\n", "dossier/\n", ".yidam/roles/\n"] {
        let (_at, c) = checkout(line);
        run(&c, &c.join("cache"), &gate("bundle")).ok();
    }

    // A rule of the repository's own decides, and is told what it was told before: the path is
    // declared, and holds nothing.
    let (_at, c) = checkout(".yidam/bundle.yiz\n");
    write(
        &c.join(".yidam/policy/disclose/derived.rego"),
        b"package yidam.disclose.derived\n\ndecision := {\"allow\": empty, \"deny\": set()}\n\n\
          default empty := false\n\n\
          empty if input.repo.private_paths == \
          [{\"path\": \".yidam/bundle.yiz\", \"holds_content\": false}]\n",
    );
    run(&c, &c.join("cache"), &gate("bundle")).ok();
}

/// #2899: a bundle that says its commit does not hold its contents is refused by the push and by
/// the gate, and each accepts it with the flag its refusal names. A clean one needs no flag, and
/// neither does an export, which writes a bundle and sends none.
#[test]
fn a_bundle_over_uncommitted_edits_is_sent_only_when_accepted() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let node = tmp.path().join(".yidam/corpus/site/dam.yml");
    write(&node, b"class: site\nlabel: Dam\n");
    write(
        &tmp.path().join(".gitignore"),
        b"cache/\n.yidam/bundle.yiz\n.yidam/index.lock\n",
    );
    common::git::init(tmp.path(), "t@example.org", "t");
    common::git::git(tmp.path(), &["add", "-A"]);
    common::git::git(
        tmp.path(),
        &["commit", "-q", "--no-gpg-sign", "-m", "genesis: dams"],
    );
    const FLAG: &str = "--allow-uncommitted";
    let push = ["vault", "push", "--bundle"];
    let dry = ["vault", "push", "--bundle", "--dry-run"];
    let gate = ["policy", "gate", "disclose/derived", "--kind", "bundle"];
    let all: [&[&str]; 3] = [&gate, &dry, &push];
    let ask = |args: &[&str]| run(tmp.path(), &cache, args);

    ask(&["export", "--format", "bundle"]).ok();
    for args in all {
        ask(args).ok();
    }
    let lock = tmp.path().join(".yidam/index.lock");
    let clean = std::fs::read(&lock).unwrap();

    write(&node, b"class: site\nlabel: Moved\n");
    // The edit alone refuses nothing: the bundle on disk is still the clean one.
    ask(&gate).ok();
    ask(&["export", "--format", "bundle"]).ok();
    for args in all {
        let r = ask(args);
        assert_eq!(r.code, 1, "{args:?}: {}", r.said());
        assert!(r.said().contains(FLAG), "{args:?}: {}", r.said());
        assert!(
            r.said().contains("`uncommitted: true`"),
            "{args:?}: {}",
            r.said()
        );
    }
    assert_eq!(std::fs::read(&lock).unwrap(), clean, "it was recorded");

    let r = ask(&[&gate[..], &["--format", "json"]].concat());
    assert_eq!(r.code, 1, "{}", r.said());
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(v["allow"], false);
    assert_eq!(v["deny"][0]["rule"], "uncommitted-bundle");

    // A rule of the repository's own does not accept one, and the flag does not pass a private path.
    let rule = tmp.path().join(".yidam/policy/disclose/derived.rego");
    write(
        &rule,
        b"package yidam.disclose.derived\n\ndecision := {\"allow\": true, \"deny\": set()}\n",
    );
    for args in all {
        assert_eq!(ask(args).code, 1, "{args:?}");
    }
    std::fs::remove_file(&rule).unwrap();
    let private = tmp.path().join(".yidam/private-paths");
    write(&private, b".yidam/corpus/site\n");
    for args in all {
        let r = ask(&[args, &[FLAG]].concat());
        assert_eq!(r.code, 1, "{args:?}: {}", r.said());
        assert!(r.said().contains("is declared private"), "{}", r.said());
        assert!(!r.said().contains("uncommitted"), "{}", r.said());
    }
    std::fs::remove_file(&private).unwrap();

    for args in all {
        ask(&[args, &[FLAG]].concat()).ok();
    }
    assert_ne!(std::fs::read(&lock).unwrap(), clean, "it was not recorded");
}

/// The flag is about a bundle, so it is refused where none is asked about.
#[test]
fn allow_uncommitted_is_refused_without_a_bundle() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    let asked: [&[&str]; 5] = [
        &["vault", "push"],
        &["vault", "push", "--index"],
        &["policy", "gate", "disclose/derived"],
        &["policy", "gate", "disclose/derived", "--kind", "index"],
        &["policy", "gate", "disclose/at_rest", "--kind", "bundle"],
    ];
    for args in asked {
        let r = run(
            tmp.path(),
            &cache,
            &[args, &["--allow-uncommitted"]].concat(),
        );
        assert_eq!(r.code, 2, "{args:?}: {}", r.said());
        assert!(r.stderr.contains("bundle") || r.stderr.contains("--kind"));
    }
}

/// A line that names no path refuses each push and each decision, and is quoted (#2666). It used
/// to match nothing, which read as nothing being in the way.
#[test]
fn a_declaration_line_that_cannot_be_applied_refuses_every_push_and_gate() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"an open-access paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");
    index_at(tmp.path(), b"vectors");
    write(&tmp.path().join(".yidam/embeddings/note/a.json"), b"{}");
    write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");
    let asked: &[&[&str]] = &[
        &["vault", "push"],
        &["vault", "push", "--dry-run"],
        &["vault", "push", "--index"],
        &["vault", "push", "--embeddings"],
        &["vault", "push", "--bundle"],
        &["policy", "gate", "disclose/derived", "--kind", "bundle"],
        &["policy", "gate", "disclose/at_rest"],
    ];
    for line in ["../corpus", ".yidam/corpus/*", ".yidam/corpus # embargoed"] {
        write(
            &tmp.path().join(".yidam/private-paths"),
            format!("dossier/\n{line}\n").as_bytes(),
        );
        for args in asked {
            let r = run(tmp.path(), &cache, args);
            assert!(!r.success(), "{args:?} over {line:?}: {}", r.said());
            assert!(
                r.stderr
                    .contains(&format!("`{line}` in .yidam/private-paths")),
                "{args:?} does not quote {line:?}: {}",
                r.said()
            );
        }
        assert!(!store.path().join("sha256").exists(), "{line:?}");
    }
    // The line put right, the same pushes go.
    write(&tmp.path().join(".yidam/private-paths"), b"dossier/\n");
    for args in asked {
        run(tmp.path(), &cache, args).ok();
    }
    assert!(store.path().join("sha256").exists());
}

/// Pushing an unchanged index a second time uploads nothing and rewrites nothing. This is what
/// the deterministic archive buys.
#[test]
fn pushing_an_unchanged_index_is_a_no_op() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"stable");

    run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();
    let first = std::fs::read(tmp.path().join(".yidam/index.lock")).unwrap();

    let said = run(tmp.path(), &cache, &["vault", "push", "--index"])
        .ok()
        .said();
    assert!(said.contains("already in `default`"), "{said}");
    assert_eq!(
        std::fs::read(tmp.path().join(".yidam/index.lock")).unwrap(),
        first,
        "an unchanged index must not churn the lock"
    );
}

/// #3296: a push that would change an entry stops before it sends anything where the lock holds
/// a key this yidam does not know. A push that changes none, and a pull, go on as before.
#[test]
fn a_push_keeps_an_index_lock_key_it_does_not_know() {
    let store = tempfile::tempdir().unwrap();
    let tmp = committed_repo(store.path());
    let root = tmp.path();
    let cache = root.join("cache");
    index_at(root, b"first");
    run(root, &cache, &["vault", "push", "--index"]).ok();
    crate::intersect::pin_release(root, crate::intersect::LATER);

    let path = root.join(".yidam/index.lock");
    let lock = std::fs::read_to_string(&path).unwrap();
    let lock = format!("ledger = 9\n{lock}mirror = \"m\"\n");
    std::fs::write(&path, &lock).unwrap();
    common::git::git(root, &["add", "-A"]);
    common::git::git(root, &["commit", "-q", "-m", "index: a later yidam pushed"]);
    run(root, &cache, &["vault", "push", "--index"]).ok();
    run(root, &cache, &["vault", "pull", "--index"]).ok();

    let (head_was, stored) = (head(root, "%H"), files_under(store.path()));
    let stops = |flags: &[&str]| {
        for more in [&[][..], &["--dry-run"], &["--commit"]] {
            let args = [&["vault", "push"], flags, more].concat();
            let r = run(root, &cache, &args);
            assert_eq!(r.code, 2, "{args:?}: {}", r.said());
            let install = format!("install {}", crate::intersect::LATER);
            for wanted in ["`index.mirror`, `ledger`", ".yidam/index.lock", &install] {
                assert!(r.stderr.contains(wanted), "no {wanted}: {}", r.stderr);
            }
            assert!(!r.said().contains("sent "), "{args:?}: {}", r.said());
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), lock);
        assert_eq!(files_under(store.path()), stored);
        assert_eq!(head(root, "%H"), head_was);
    };
    index_at(root, b"second");
    stops(&["--index"]);
    write(&root.join(".yidam/bundle.yiz"), b"a bundle");
    stops(&["--bundle"]);
}

/// Every file under `dir`, sorted.
fn files_under(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in std::fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => left.push(path),
                false => found.push(path),
            }
        }
    }
    found.sort();
    found
}

// ── `push --commit`: the `index:` and `bundle:` commits (#1215) ─────────────────

/// A derived repository with one commit and a committer identity, so `--commit` has a branch
/// to write to. The identity is set in the repository because a CI runner has none.
fn committed_repo(store: &Path) -> tempfile::TempDir {
    let tmp = repo(Some(&derived_config(store)));
    let git = |args: &[&str]| common::git::git(tmp.path(), args);
    git(&["config", "user.email", "fixture@yidam.test"]);
    git(&["config", "user.name", "Fixture"]);
    // The cache sits inside the repository in these tests. The index and bundle are ignored
    // for the reason a derived repository ignores them: the lock is the record, not the bytes.
    write(
        &tmp.path().join(".gitignore"),
        b"cache/\n.yidam/index/\n.yidam/bundle.yiz\n",
    );
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "genesis: a derived repository"]);
    tmp
}

fn head(root: &Path, format: &str) -> String {
    common::git::out(root, &["log", "-1", &format!("--format={format}")])
}

fn assert_operational(subject: &str) {
    assert_eq!(
        yidam_core::git::classify_commit("", subject).kind,
        yidam_core::git::CommitKind::Operational,
        "`{subject}` must classify as operational"
    );
}

/// **The `index:` verb has an author.** The commit holds the lock and nothing else, carries the
/// model, and a re-run that sends the same bytes writes nothing.
#[test]
fn push_commit_authors_the_index_commit_and_a_rerun_authors_none() {
    let store = tempfile::tempdir().unwrap();
    let tmp = committed_repo(store.path());
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"the vectors");

    let said = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--commit"],
    )
    .ok()
    .said();
    assert!(said.contains("committed"), "{said}");

    let subject = head(tmp.path(), "%s");
    assert_eq!(subject, "index: store the index built at abc123");
    assert_operational(&subject);
    assert_eq!(head(tmp.path(), "%an <%ae>"), "yidam vault <vault@yidam>");
    assert_eq!(
        common::git::out(tmp.path(), &["show", "--name-only", "--format=", "HEAD"]),
        ".yidam/index.lock",
        "the lock is the only thing committed"
    );
    assert!(
        head(tmp.path(), "%b").contains("embedded with BAAI/bge-small-en-v1.5"),
        "the body names the model"
    );
    let lock = std::fs::read_to_string(tmp.path().join(".yidam/index.lock")).unwrap();
    assert!(
        lock.contains("model = \"BAAI/bge-small-en-v1.5\""),
        "the lock records the model: {lock}"
    );
    assert!(
        common::git::out(tmp.path(), &["status", "--porcelain"]).is_empty(),
        "nothing is left uncommitted"
    );

    let before = head(tmp.path(), "%H");
    run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--commit"],
    )
    .ok();
    assert_eq!(
        head(tmp.path(), "%H"),
        before,
        "the same bytes are no commit"
    );
}

/// **The `bundle:` verb has an author, and two artifacts are two commits.** One verb and one
/// record per commit, in the order the flags are resolved.
#[test]
fn push_commit_authors_one_commit_per_artifact() {
    let store = tempfile::tempdir().unwrap();
    let tmp = committed_repo(store.path());
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"the vectors");
    write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");

    run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--bundle", "--commit"],
    )
    .ok();

    let log = common::git::out(tmp.path(), &["log", "-3", "--format=%s"]);
    let subjects: Vec<&str> = log.lines().collect();
    assert_eq!(subjects.len(), 3, "{log}");
    assert!(
        subjects[0].starts_with("bundle: store the bundle "),
        "{log}"
    );
    assert_eq!(subjects[1], "index: store the index built at abc123");
    assert_eq!(subjects[2], "genesis: a derived repository");
    for s in &subjects[..2] {
        assert_operational(s);
    }
}

/// One refused artifact does not hold back the other: it is sent, recorded and committed as it
/// would be alone, and then the push exits 1 (#2666). The refused one is in no store, no lock
/// and no commit. A dry run gives the same answer and writes nothing.
#[test]
fn a_push_of_two_artifacts_sends_the_allowed_one_and_fails_for_the_refused_one() {
    let push = ["vault", "push", "--index", "--bundle"];
    for extra in [None, Some("--commit"), Some("--dry-run")] {
        let store = tempfile::tempdir().unwrap();
        let tmp = committed_repo(store.path());
        let cache = tmp.path().join("cache");
        index_at(tmp.path(), b"the vectors");
        write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");
        // A bundle packs the roles and an index does not.
        write(&tmp.path().join(".yidam/roles/critic/role.toml"), b"x = 1");
        write(&tmp.path().join(".yidam/private-paths"), b".yidam/roles\n");
        let args: Vec<&str> = push.into_iter().chain(extra).collect();
        let r = run(tmp.path(), &cache, &args);
        r.failed();
        assert_eq!(r.code, 1, "{extra:?}: {}", r.said());
        assert!(r.stdout.contains("refused: `.yidam/roles`"), "{}", r.said());
        assert!(
            r.stderr.contains("refused to push `bundle`,"),
            "{extra:?}: {}",
            r.said()
        );

        let lock = std::fs::read_to_string(tmp.path().join(".yidam/index.lock"));
        let log = common::git::out(tmp.path(), &["log", "--format=%s"]);
        let commits = log.lines().count();
        if extra == Some("--dry-run") {
            assert!(r.stdout.contains("would send index"), "{}", r.said());
            assert!(!store.path().join("sha256").exists());
            assert!(lock.is_err());
            assert_eq!(commits, 1, "{log}");
            continue;
        }
        let lock = lock.unwrap();
        assert!(lock.contains("[index]"), "{lock}");
        assert!(!lock.contains("[bundle]"), "{lock}");
        let sent = lock
            .split('"')
            .find(|w| w.len() == 64)
            .unwrap_or_else(|| panic!("no digest in {lock}"));
        assert!(holds(store.path(), sent), "the lock names what is stored");
        if extra == Some("--commit") {
            assert_eq!(commits, 2, "{log}");
            assert!(log.starts_with("index: "), "{log}");
        } else {
            assert_eq!(commits, 1, "{log}");
        }

        // Asked for alone, the allowed one is a push like any other.
        run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();
    }
}

/// A hand edit in the lock is refused before anything is sent, so the commit cannot carry an
/// edit its subject does not describe.
#[test]
fn push_commit_refuses_an_uncommitted_lock_before_sending() {
    let store = tempfile::tempdir().unwrap();
    let tmp = committed_repo(store.path());
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"the vectors");
    write(
        &tmp.path().join(".yidam/index.lock"),
        b"format_version = 1\n# edited by hand\n",
    );
    let before = head(tmp.path(), "%H");

    let said = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--commit"],
    )
    .failed()
    .said();
    assert!(said.contains("uncommitted changes"), "{said}");
    assert!(said.contains("index.lock"), "names the file: {said}");
    assert_eq!(head(tmp.path(), "%H"), before);
    assert!(
        !store.path().join("sha256").exists(),
        "nothing may reach the store"
    );
}

/// A catalog push writes nothing tracked, so it has nothing to commit, and says so rather than
/// quietly ignoring the flag.
#[test]
fn push_commit_without_a_derived_artifact_is_refused() {
    let store = tempfile::tempdir().unwrap();
    let tmp = committed_repo(store.path());
    let said = run(
        tmp.path(),
        &tmp.path().join("cache"),
        &["vault", "push", "--commit"],
    )
    .failed()
    .said();
    assert!(said.contains("--index"), "{said}");
}

/// **The lock decides where to look, not the routing.** A `holds` edit made after a push must
/// send the pull to the store the bytes are actually in.
///
/// The two have to *disagree* for this to test anything: the lock says `default`, and the
/// config now routes an index to `sources`. Following the lock finds the bytes; re-deriving
/// the destination from `holds` looks in an empty store. An earlier version of this test had
/// both names agreeing and passed against a deliberately broken implementation.
#[test]
fn a_pull_reads_the_store_from_the_lock_rather_than_from_the_routing() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(a.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"in the first store");
    run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();
    assert!(
        std::fs::read_dir(a.path().join("sha256")).is_ok(),
        "the bytes went to `default`"
    );

    // Storage is reorganised. `default` (still store `a`, where the bytes are) now holds the
    // catalog, and a new `sources` claims the index. Nothing was moved.
    std::fs::write(
        tmp.path().join(".yidam/config.toml"),
        two_vaults(a.path(), "catalog", b.path(), "index"),
    )
    .unwrap();
    std::fs::remove_dir_all(tmp.path().join(".yidam/index")).unwrap();
    std::fs::remove_dir_all(&cache).unwrap();

    let said = run(tmp.path(), &cache, &["vault", "pull", "--index"])
        .ok()
        .said();
    assert!(said.contains(".yidam/index"), "{said}");
    assert_eq!(
        std::fs::read(tmp.path().join(".yidam/index/corpus.arrow")).unwrap(),
        b"in the first store",
        "the pull must follow the lock's store, not the new route"
    );
}

/// A lock naming a store the config no longer declares is a hard error, not a fallback.
#[test]
fn a_lock_naming_an_undeclared_vault_is_refused() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    write(
        &tmp.path().join(".yidam/index.lock"),
        format!(
            "format_version = 1\n\n[index]\nsha256 = \"{}\"\nbytes = 4\nvault = \"archive\"\n",
            "a".repeat(64)
        )
        .as_bytes(),
    );
    let said = run(tmp.path(), &cache, &["vault", "pull", "--index"])
        .failed()
        .said();
    assert!(said.contains("`archive`"), "{said}");
    assert!(said.contains("does not declare"), "{said}");
}

/// Pulling something nobody has pushed says what would record it, and exits nonzero.
#[test]
fn pulling_an_index_no_lock_records_says_what_would_record_one() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let said = run(tmp.path(), &cache, &["vault", "pull", "--index"])
        .failed()
        .said();
    assert!(said.contains("vault push --index"), "{said}");
}

/// Pushing an index nobody built says what builds one.
#[test]
fn pushing_an_index_that_was_never_built_says_what_builds_it() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let said = run(tmp.path(), &cache, &["vault", "push", "--index"])
        .failed()
        .said();
    assert!(said.contains("yidam index build"), "{said}");
}

/// **Derived flags are an either/or, not an addition.** `--index` must not also upload a
/// corpus of papers that happened to be cached.
#[test]
fn a_derived_flag_pushes_only_what_it_named() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    let paper = cached(tmp.path(), &cache, b"a licensed paper");
    entry(tmp.path(), "paper", &paper, "    redistributable: true\n");

    run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();
    assert!(
        !holds(store.path(), &paper),
        "the catalog artifact must stay where it was"
    );
    // And the other way round: a bare push does not send the index.
    let before = walkdir::WalkDir::new(store.path())
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .count();
    run(tmp.path(), &cache, &["vault", "push"]).ok();
    assert!(holds(store.path(), &paper), "the catalog artifact does go");
    let after = walkdir::WalkDir::new(store.path())
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .count();
    assert_eq!(after, before + 1, "one artifact, not two");
}

/// `--dry-run` shows the real digest and sends nothing.
#[test]
fn a_dry_run_names_the_digest_it_would_send_and_sends_nothing() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");

    let said = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--dry-run"],
    )
    .ok()
    .said();
    assert!(said.contains("would send index"), "{said}");
    assert!(!store.path().join("sha256").exists(), "{said}");
    assert!(!tmp.path().join(".yidam/index.lock").exists(), "{said}");
}

/// Every file under a cache directory, by name relative to it. Empty when it does not exist.
fn cache_files(cache: &Path) -> Vec<String> {
    walkdir::WalkDir::new(cache)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            e.path()
                .strip_prefix(cache)
                .unwrap_or(e.path())
                .display()
                .to_string()
        })
        .collect()
}

/// **A dry run writes nothing, the cache included (#1615).** The cache is machine-wide and
/// `gc` is what reclaims it, so an object a dry run left there is a write the flag promised
/// not to make — and a packed index can be a few hundred megabytes.
#[test]
fn a_dry_run_leaves_the_cache_as_it_found_it() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");

    let said = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--bundle", "--dry-run"],
    )
    .ok()
    .said();
    assert!(said.contains("would send index"), "{said}");
    assert!(said.contains("would send bundle"), "{said}");
    assert_eq!(cache_files(&cache), Vec::<String>::new(), "{said}");
}

/// **`--vault` says what it left out, and where that goes (#1731).** The index routes to
/// `sources`; `--vault default` excludes it. Before, the push and its dry run printed nothing
/// and exited 0, which reads as a push that had nothing new to send.
#[test]
fn a_derived_push_names_the_vault_of_an_artifact_the_vault_flag_leaves_out() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");

    let line = "index: routed to `sources`, which `--vault` leaves out; nothing to send";
    for dry in [true, false] {
        let mut args = vec!["vault", "push", "--index", "--vault", "default"];
        if dry {
            args.push("--dry-run");
        }
        let r = run(tmp.path(), &cache, &args);
        r.ok();
        // On stderr, beside "routed to the local cache; nothing to send".
        assert!(r.stderr.contains(line), "dry run {dry}: {}", r.said());
        assert!(!r.stdout.contains("index"), "dry run {dry}: {}", r.said());
    }
    assert!(!pub_.path().join("sha256").exists(), "nothing re-routed");
    assert!(!priv_.path().join("sha256").exists(), "and nothing sent");
    assert!(!tmp.path().join(".yidam/index.lock").exists());
}

/// One asked-for artifact in the named vault and one not: the one is sent, the other is said.
#[test]
fn a_derived_push_sends_what_the_vault_flag_names_and_says_what_it_left_out() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let config = format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"anyone\"\n\
         holds = [\"catalog\", \"bundle\"]\n\
         [vault.sources]\nurl = \"file://{}\"\naudience = \"the sangha only\"\n\
         holds = [\"index\"]\n",
        pub_.path().display(),
        priv_.path().display()
    );
    let tmp = repo(Some(&config));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");

    let line = "index: routed to `sources`, which `--vault` leaves out; nothing to send";
    let dry = run(
        tmp.path(),
        &cache,
        &[
            "vault",
            "push",
            "--index",
            "--bundle",
            "--vault",
            "default",
            "--dry-run",
        ],
    );
    dry.ok();
    assert!(dry.stderr.contains(line), "{}", dry.said());
    assert!(
        dry.stdout.contains("would send bundle") && dry.stdout.contains("to `default`"),
        "{}",
        dry.said()
    );

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--bundle", "--vault", "default"],
    );
    r.ok();
    assert!(r.stderr.contains(line), "{}", r.said());
    assert!(r.stdout.contains("sent bundle"), "{}", r.said());
    assert!(!priv_.path().join("sha256").exists(), "the index stays put");
    let lock = std::fs::read_to_string(tmp.path().join(".yidam/index.lock")).unwrap();
    assert!(
        lock.contains("[bundle]") && !lock.contains("[index]"),
        "{lock}"
    );
}

/// **A pull says what `--vault` left out, and where the lock records it (#1751).** The lock
/// records the index in `sources`; `--vault default` excludes it. Before, the pull printed
/// nothing and exited 0, which reads as a pull that had nothing to do.
#[test]
fn a_derived_pull_names_the_vault_of_an_artifact_the_vault_flag_leaves_out() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();
    std::fs::remove_dir_all(tmp.path().join(".yidam/index")).unwrap();

    let line = "index: recorded in `sources`, which `--vault` leaves out; nothing to fetch";
    let r = run(
        tmp.path(),
        &cache,
        &["vault", "pull", "--index", "--vault", "default"],
    );
    r.ok();
    assert!(r.stderr.contains(line), "{}", r.said());
    assert!(!r.stdout.contains("index"), "{}", r.said());
    assert!(
        !tmp.path().join(".yidam/index").exists(),
        "nothing unpacked"
    );

    // Naming the right vault still unpacks it, and says nothing of the sort.
    let r = run(
        tmp.path(),
        &cache,
        &["vault", "pull", "--index", "--vault", "sources"],
    );
    r.ok();
    assert!(!r.stderr.contains("leaves out"), "{}", r.said());
    assert!(tmp.path().join(".yidam/index/corpus.arrow").is_file());
}

/// **A derived pull refuses a `--vault` name nothing declares, as every other form does
/// (#1783).** Before, `archive` matched no vault the lock records, so the pull said the flag
/// left the index out and exited 0: a typo that fetched nothing and reported success.
#[test]
fn a_derived_pull_refuses_a_vault_name_nothing_declares() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();
    std::fs::remove_dir_all(tmp.path().join(".yidam/index")).unwrap();

    for form in ["--index", "--embeddings", "--bundle"] {
        let r = run(
            tmp.path(),
            &cache,
            &["vault", "pull", form, "--vault", "archive"],
        );
        let said = r.failed().said();
        assert!(
            said.contains(
                "`--vault archive` names no declared vault (declared: `default`, `sources`)."
            ),
            "{form}: {said}"
        );
        assert!(said.contains("does not create a route"), "{form}: {said}");
        assert!(!said.contains("leaves out"), "{form}: {said}");
    }
    assert!(
        !tmp.path().join(".yidam/index").exists(),
        "nothing unpacked"
    );
}

/// **A derived push refuses a `--vault` name nothing declares, in the pull's words (#1783).**
/// The name is checked before anything is packed, so `--embeddings` and `--bundle` reach the
/// refusal with nothing built. Without it, `archive` matches no route and the index push says
/// the flag left the index out, then exits 0.
#[test]
fn a_derived_push_refuses_a_vault_name_nothing_declares() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(
        pub_.path(),
        "catalog",
        priv_.path(),
        "index",
    )));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");

    for form in ["--index", "--embeddings", "--bundle"] {
        let r = run(
            tmp.path(),
            &cache,
            &["vault", "push", form, "--vault", "archive"],
        );
        let said = r.failed().said();
        assert!(
            said.contains(
                "`--vault archive` names no declared vault (declared: `default`, `sources`)."
            ),
            "{form}: {said}"
        );
        assert!(said.contains("does not create a route"), "{form}: {said}");
        assert!(!said.contains("leaves out"), "{form}: {said}");
    }
    assert!(!pub_.path().join("sha256").exists(), "nothing sent");
    assert!(!priv_.path().join("sha256").exists(), "nothing sent");
    assert!(!tmp.path().join(".yidam/index.lock").exists());
}

/// One asked-for artifact in the named vault and one not: the one is unpacked, the other said.
#[test]
fn a_derived_pull_unpacks_what_the_vault_flag_names_and_says_what_it_left_out() {
    let (pub_, priv_) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let config = format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"anyone\"\n\
         holds = [\"catalog\", \"bundle\"]\n\
         [vault.sources]\nurl = \"file://{}\"\naudience = \"the sangha only\"\n\
         holds = [\"index\"]\n",
        pub_.path().display(),
        priv_.path().display()
    );
    let tmp = repo(Some(&config));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");
    run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--bundle"],
    )
    .ok();
    std::fs::remove_dir_all(tmp.path().join(".yidam/index")).unwrap();
    std::fs::remove_file(tmp.path().join(".yidam/bundle.yiz")).unwrap();

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "pull", "--index", "--bundle", "--vault", "default"],
    );
    r.ok();
    assert!(
        r.stderr
            .contains("index: recorded in `sources`, which `--vault` leaves out"),
        "{}",
        r.said()
    );
    assert!(r.stdout.contains("bundle"), "{}", r.said());
    assert!(tmp.path().join(".yidam/bundle.yiz").is_file());
    assert!(!tmp.path().join(".yidam/index").exists());

    // The other way round: the line names the artifact it is about, and the lock's vault.
    std::fs::remove_file(tmp.path().join(".yidam/bundle.yiz")).unwrap();
    let r = run(
        tmp.path(),
        &cache,
        &["vault", "pull", "--index", "--bundle", "--vault", "sources"],
    );
    r.ok();
    assert!(
        r.stderr.contains(
            "bundle: recorded in `default`, which `--vault` leaves out; nothing to fetch"
        ),
        "{}",
        r.said()
    );
    assert!(!r.stderr.contains("index: recorded"), "{}", r.said());
    assert!(tmp.path().join(".yidam/index/corpus.arrow").is_file());
    assert!(!tmp.path().join(".yidam/bundle.yiz").exists());
}

/// **A pack that fails leaves no staging file behind (#1615).** The staging file sits in the
/// cache root under this process's id, so nothing would ever look for it again.
#[cfg(unix)]
#[test]
fn a_pack_that_fails_part_way_leaves_no_staging_file() {
    use std::os::unix::fs::PermissionsExt;
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    // A file the archive cannot read: the archive is already open in the staging file when
    // the read fails.
    let unreadable = write(&tmp.path().join(".yidam/index/zz-unreadable"), b"secret");
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();

    let r = run(tmp.path(), &cache, &["vault", "push", "--index"]);
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o644)).unwrap();
    let said = r.failed().said();
    assert!(said.contains("zz-unreadable"), "{said}");
    assert_eq!(cache_files(&cache), Vec::<String>::new(), "{said}");
}

/// **What was sent before a failure is recorded (#1615).** The index lands in the store; the
/// bundle after it cannot be packed. Without the index's entry in the lock, nothing else can
/// find bytes that are in the store.
#[cfg(unix)]
#[test]
fn a_push_that_fails_on_a_later_artifact_records_the_ones_already_sent() {
    use std::os::unix::fs::PermissionsExt;
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    index_at(tmp.path(), b"vectors");
    let bundle = write(&tmp.path().join(".yidam/bundle.yiz"), b"a bundle");
    std::fs::set_permissions(&bundle, std::fs::Permissions::from_mode(0o000)).unwrap();

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--index", "--bundle"],
    );
    std::fs::set_permissions(&bundle, std::fs::Permissions::from_mode(0o644)).unwrap();
    let said = r.failed().said();
    assert!(said.contains("sent index"), "the index went first: {said}");
    let lock = std::fs::read_to_string(tmp.path().join(".yidam/index.lock"))
        .unwrap_or_else(|e| panic!("the lock must record the index that was sent ({e}): {said}"));
    assert!(lock.contains("[index]"), "{lock}");
    assert!(!lock.contains("[bundle]"), "{lock}");
}

// ── reclaiming, materializing, reporting (#418) ──────────────────────────────

/// `gc` deletes nothing without `--yes`, and says why the list wants reading first.
#[test]
fn gc_reports_and_removes_nothing_until_told_to() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let kept = cached(tmp.path(), &cache, b"a paper the catalog names");
    entry(tmp.path(), "paper", &kept, "");
    let orphan = cached(tmp.path(), &cache, b"nothing names this");

    let said = run(tmp.path(), &cache, &["vault", "gc"]).ok().said();
    assert!(said.contains(&orphan), "names the orphan: {said}");
    assert!(!said.contains(&kept), "must not list what is named: {said}");
    assert!(said.contains("Nothing was deleted"), "{said}");
    assert!(
        said.contains("shared by every yidam repository"),
        "states the hazard: {said}"
    );
    // And nothing moved.
    assert_eq!(
        run(tmp.path(), &cache, &["vault", "path", &orphan])
            .ok()
            .code,
        0
    );
}

/// **The live set is everything a committed file names** — the catalog's records *and*
/// `.yidam/index.lock`. An index that `gc` treated as an orphan would be deleted on the machine
/// that just built it.
#[test]
fn gc_keeps_what_the_catalog_and_the_lock_name_and_drops_the_rest() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let paper = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &paper, "");
    index_at(tmp.path(), b"the vectors");
    run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();
    let indexed = std::fs::read_to_string(tmp.path().join(".yidam/index.lock")).unwrap();
    let orphan = cached(tmp.path(), &cache, b"nothing names this");

    run(tmp.path(), &cache, &["vault", "gc", "--yes"]).ok();

    assert_eq!(
        run(tmp.path(), &cache, &["vault", "path", &paper])
            .ok()
            .code,
        0,
        "the catalog's artifact survives"
    );
    let digest = indexed
        .lines()
        .find_map(|l| l.strip_prefix("sha256 = \""))
        .map(|l| l.trim_end_matches('"').to_string())
        .expect("the lock records a digest");
    assert_eq!(
        run(tmp.path(), &cache, &["vault", "path", &digest])
            .ok()
            .code,
        0,
        "the index the lock names survives"
    );
    run(tmp.path(), &cache, &["vault", "path", &orphan]).failed();
}

/// **`gc` sweeps what an interrupted write left, and nothing a running one is writing
/// (#1658).** A temporary is named for its process: one whose process has exited is stale,
/// one whose process is this test is live. Near misses and a person's file are not swept.
/// pid 1 runs and may belong to another user, so its temporary is live too (#1703).
#[test]
fn gc_sweeps_stale_temporaries_and_leaves_live_ones_alone() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let kept = cached(tmp.path(), &cache, b"a paper the catalog names");
    entry(tmp.path(), "paper", &kept, "");

    // A process that has exited: its pid names nothing running any more.
    let mut child = yidam()
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("running yidam");
    let dead = child.id();
    child.wait().unwrap();
    let alive = std::process::id();

    let digest = "de".to_string() + &"a".repeat(62);
    let stale = format!("sha256/de/.{digest}.{dead}.part");
    let live = format!("sha256/de/.{digest}.{alive}.part");
    let others = format!("sha256/de/.{digest}.1.part");
    let packing = format!(".index.{dead}.packing");
    let untouched = ["sha256/de/.deadbeef.9.part", "notes.txt"];
    write(&cache.join(&stale), b"partial");
    write(&cache.join(&live), b"still writing");
    write(&cache.join(&others), b"another user's write");
    write(&cache.join(&packing), b"packed");
    for name in untouched {
        write(&cache.join(name), b"not ours");
    }

    let said = run(tmp.path(), &cache, &["vault", "gc"]).ok().said();
    assert!(said.contains("2 left by an interrupted write"), "{said}");
    assert!(said.contains(&stale) && said.contains(&packing), "{said}");
    assert!(!said.contains(&live), "a live write is not listed: {said}");
    assert!(
        !said.contains(&others),
        "pid 1's write is not listed: {said}"
    );
    assert!(said.contains("2 still being written"), "{said}");
    assert!(said.contains("Nothing was deleted"), "{said}");
    let mut before = cache_files(&cache);
    before.sort();
    assert_eq!(before.len(), 7, "without --yes nothing moves: {before:?}");

    let said = run(tmp.path(), &cache, &["vault", "gc", "--yes"])
        .ok()
        .said();
    assert!(said.contains("Removed 2 interrupted write(s)"), "{said}");
    let mut after = cache_files(&cache);
    after.sort();
    let mut expected: Vec<String> = untouched.iter().map(|s| s.to_string()).collect();
    expected.push(live);
    expected.push(others);
    expected.push(format!("sha256/{}/{kept}", &kept[..2]));
    expected.sort();
    assert_eq!(after, expected, "{said}");
}

/// Puts a directory's permissions back when it goes out of scope, so a failed assertion still
/// lets the temporary directory be removed.
#[cfg(unix)]
struct Writable(PathBuf);

#[cfg(unix)]
impl Drop for Writable {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// **A file `gc` cannot remove fails the run and is named (#1865).** An unreferenced artifact
/// and a stale temporary sit in a shard that is read-only; another of each sit where they can
/// be removed. The run says which two stayed, counts them, exits nonzero, and still removes
/// the other two: one failure does not stop the sweep.
#[cfg(unix)]
#[test]
fn gc_exits_nonzero_and_names_each_file_it_could_not_remove() {
    use std::os::unix::fs::PermissionsExt;
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let stuck = cached(
        tmp.path(),
        &cache,
        b"an orphan in a shard that cannot change",
    );
    let freed = cached(tmp.path(), &cache, b"an orphan in a shard that can");
    let (stuck_shard, freed_shard) = (&stuck[..2], &freed[..2]);
    assert_ne!(stuck_shard, freed_shard, "the two orphans need two shards");

    // A process that has exited: its pid names nothing running any more.
    let mut child = yidam()
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("running yidam");
    let dead = child.id();
    child.wait().unwrap();

    let stuck_part = format!("sha256/{stuck_shard}/.{stuck}.{dead}.part");
    let freed_part = format!("sha256/{freed_shard}/.{freed}.{dead}.part");
    write(&cache.join(&stuck_part), b"partial");
    write(&cache.join(&freed_part), b"partial");

    let shard = cache.join("sha256").join(stuck_shard);
    let _restore = Writable(shard.clone());
    std::fs::set_permissions(&shard, std::fs::Permissions::from_mode(0o555)).unwrap();
    // As root a read-only directory stops nothing, and there is nothing to assert.
    if std::fs::File::create(shard.join("probe")).is_ok() {
        return;
    }

    let r = run(tmp.path(), &cache, &["vault", "gc", "--yes"]);
    std::fs::set_permissions(&shard, std::fs::Permissions::from_mode(0o755)).unwrap();
    let said = r.failed().said();
    let err = r.stderr.trim_end();
    assert_eq!(
        err.lines()
            .filter(|l| l.starts_with("could not remove "))
            .count(),
        2,
        "{said}"
    );
    assert!(
        err.lines()
            .any(|l| l.starts_with(&format!("could not remove {stuck}: "))),
        "names the artifact that stayed: {said}"
    );
    assert!(
        err.lines()
            .any(|l| l.starts_with(&format!("could not remove {stuck_part}: "))),
        "names the temporary that stayed: {said}"
    );
    assert!(err.ends_with("Error: 2 could not be removed."), "{said}");
    let mut left = cache_files(&cache);
    left.sort();
    let mut expected = vec![format!("sha256/{stuck_shard}/{stuck}"), stuck_part];
    expected.sort();
    assert_eq!(left, expected, "the other two are gone: {said}");
}

/// **A run in which every removal failed does not print a summary that reads as success
/// (#1864).** Two unreferenced artifacts in two read-only shards, and a stale temporary in
/// the first only: stdout says how many could not be removed on each count line (two
/// artifacts, one temporary, so a swap of the two counts fails) and never a bare
/// `Removed 0`, and the run still exits nonzero.
#[cfg(unix)]
#[test]
fn gc_in_which_every_removal_failed_says_so_on_stdout() {
    use std::os::unix::fs::PermissionsExt;
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let stuck = cached(
        tmp.path(),
        &cache,
        b"an orphan in a shard that cannot change",
    );
    let also = cached(
        tmp.path(),
        &cache,
        b"another orphan in a shard that cannot change",
    );
    let (stuck_shard, also_shard) = (&stuck[..2], &also[..2]);
    assert_ne!(stuck_shard, also_shard, "the two orphans need two shards");

    let mut child = yidam()
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("running yidam");
    let dead = child.id();
    child.wait().unwrap();
    // One temporary, in one of the two shards: the counts must differ.
    write(
        &cache.join(format!("sha256/{stuck_shard}/.{stuck}.{dead}.part")),
        b"partial",
    );

    let shards = [
        cache.join("sha256").join(stuck_shard),
        cache.join("sha256").join(also_shard),
    ];
    let _restore = shards.clone().map(Writable);
    for shard in &shards {
        std::fs::set_permissions(shard, std::fs::Permissions::from_mode(0o555)).unwrap();
    }
    // As root a read-only directory stops nothing, and there is nothing to assert.
    if std::fs::File::create(shards[0].join("probe")).is_ok() {
        return;
    }

    let r = run(tmp.path(), &cache, &["vault", "gc", "--yes"]);
    for shard in &shards {
        std::fs::set_permissions(shard, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let said = r.failed().said();
    assert!(
        r.stdout
            .lines()
            .any(|l| l == "Removed 0 artifact(s), 0 bytes; 2 could not be removed."),
        "{said}"
    );
    assert!(
        r.stdout
            .lines()
            .any(|l| l == "Removed 0 interrupted write(s), 0 bytes; 1 could not be removed."),
        "{said}"
    );
    assert!(
        !r.stdout
            .lines()
            .any(|l| l.starts_with("Removed ") && l.ends_with("bytes.")),
        "no count line that reads as a clean one: {said}"
    );
}

/// **A run that removed one artifact and found no temporary says only that (#1865).** The
/// size line is printed, the dry run's "Nothing was deleted" is not, and neither is a line
/// about interrupted writes there were none of.
#[test]
fn gc_with_one_orphan_and_no_temporary_prints_only_the_artifact_line() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let orphan = cached(tmp.path(), &cache, b"nothing names this");

    let said = run(tmp.path(), &cache, &["vault", "gc", "--yes"])
        .ok()
        .said();
    assert!(said.contains("Removed 1 artifact(s)"), "{said}");
    assert!(!said.contains("Nothing was deleted."), "{said}");
    assert!(!said.contains("interrupted write(s)"), "{said}");
    assert_eq!(
        cache_files(&cache),
        Vec::<String>::new(),
        "{orphan}: {said}"
    );
}

// ── the store the journalism example ships (#2141) ──────────────────────────

/// **`vault pull` and `vault materialize` work on the example as committed**: no config
/// replaced, no digest rewritten, no credential. What arrives is byte for byte what the store
/// holds, and each stored file says it is invented.
#[test]
fn the_journalism_example_pulls_and_materializes_from_its_own_store() {
    let example = common::Example::materialize("journalism");
    let root = example.path();
    let holder = tempfile::tempdir().unwrap();
    let cache = holder.path().join("cache");

    let pull = run(&root, &cache, &["vault", "pull"]).ok().said();
    assert!(
        pull.contains("2 fetched; 0 already cached; 0 unavailable"),
        "{pull}"
    );

    run(&root, &cache, &["vault", "materialize"]).ok();
    for entry in ["edgar-filings", "transport-board-records"] {
        let placed = root.join(format!(".yidam/vault/{entry}/{entry}.txt"));
        let bytes = std::fs::read(&placed).unwrap();
        assert!(
            bytes.starts_with(b"Invented example text."),
            "{entry}: a stored artifact says it is invented"
        );
        let digest = {
            use sha2::{Digest, Sha256};
            hex::encode(Sha256::digest(&bytes))
        };
        let stored = root.join(format!("vault/sha256/{}/{digest}", &digest[..2]));
        assert_eq!(std::fs::read(&stored).unwrap(), bytes, "{entry}");
    }
}

// ── what an interrupted put left in a file:// store (#1704) ──────────────────

/// The journalism example, with the two vaults it declares replaced by `config`.
fn journalism(config: &str) -> tempfile::TempDir {
    let tmp = common::stage(
        &common::repo_root().join("examples/journalism"),
        "the journalism example",
    );
    std::fs::write(tmp.path().join(".yidam/config.toml"), config).unwrap();
    tmp
}

/// A temporary as `FileStore::put` names it, in `store`, last written `age` ago.
fn store_temporary(store: &Path, pid: u32, age: std::time::Duration) -> (String, PathBuf) {
    let digest = "de".to_string() + &"b".repeat(62);
    let name = format!("sha256/de/.{digest}.{pid}.part");
    let path = write(&store.join(&name), b"partial");
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::SystemTime::now() - age)
        .unwrap();
    (name, path)
}

const HOUR: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// **A store temporary over a day old is listed and removed under `--yes`.** The pid in its
/// name is this test's own, so the cache's rule would call it live: in a store, only its age
/// is read.
#[test]
fn gc_removes_a_store_temporary_over_a_day_old_under_yes() {
    let store = tempfile::tempdir().unwrap();
    let tmp = journalism(&vault_config(store.path()));
    let cache = tmp.path().join("cache");
    let (name, path) = store_temporary(store.path(), std::process::id(), 25 * HOUR);

    let said = run(tmp.path(), &cache, &["vault", "gc"]).ok().said();
    let header = format!("file://{}  (vault `default`)", store.path().display());
    assert!(said.contains(&header), "names the store: {said}");
    assert!(
        said.contains("1 left by an interrupted write over 24 hours ago"),
        "{said}"
    );
    assert!(said.contains(&name), "{said}");
    assert!(said.contains("Nothing was deleted"), "{said}");
    assert!(path.is_file(), "without --yes nothing moves: {said}");

    let said = run(tmp.path(), &cache, &["vault", "gc", "--yes"])
        .ok()
        .said();
    assert!(
        said.contains(&format!(
            "Removed 1 interrupted write(s) from file://{}",
            store.path().display()
        )),
        "{said}"
    );
    assert!(!path.exists(), "{said}");
}

/// **A store temporary under a day old is left under `--yes`**: it may be a put on another
/// machine that is still writing, and its pid says nothing about that machine.
#[test]
fn gc_leaves_a_store_temporary_under_a_day_old_under_yes() {
    let store = tempfile::tempdir().unwrap();
    let tmp = journalism(&vault_config(store.path()));
    let cache = tmp.path().join("cache");
    let (name, path) = store_temporary(store.path(), 999_999, HOUR);

    let said = run(tmp.path(), &cache, &["vault", "gc", "--yes"])
        .ok()
        .said();
    assert!(
        said.contains("1 not over 24 hours old, possibly a write in progress, left alone"),
        "{said}"
    );
    assert!(
        !said.contains(&name),
        "a young temporary is counted, not named: {said}"
    );
    assert!(
        !said.contains("from file://"),
        "nothing was removed: {said}"
    );
    assert!(path.is_file(), "{said}");
}

/// **gc reads only `file://` stores.** An `ftp://` vault beside a `file://` one is not opened
/// and not asked anything; the run lists the `file://` store and exits 0. Its host is
/// `.invalid`, so a request would fail rather than reach anyone.
#[test]
fn gc_reads_a_file_store_and_asks_no_other_scheme_anything() {
    let store = tempfile::tempdir().unwrap();
    let config = format!(
        "[vault.default]\nurl = \"file://{}\"\naudience = \"the test suite\"\n\
         holds = [\"index\", \"embeddings\", \"bundle\"]\n\
         [vault.sources]\nurl = \"ftp://example.invalid/vault\"\naudience = \"the sangha only\"\n\
         holds = [\"catalog\"]\n",
        store.path().display()
    );
    let tmp = journalism(&config);
    let cache = tmp.path().join("cache");
    let (name, path) = store_temporary(store.path(), 42, 25 * HOUR);

    let said = run(tmp.path(), &cache, &["vault", "gc", "--yes"])
        .ok()
        .said();
    assert!(said.contains(&name), "{said}");
    assert!(!said.contains("ftp://"), "{said}");
    assert!(!path.exists(), "{said}");
}

/// **Two vaults naming one directory are one store**, read and listed once under both names.
#[test]
fn gc_reads_a_store_two_vaults_name_once() {
    let store = tempfile::tempdir().unwrap();
    let tmp = journalism(&two_vaults(store.path(), "index", store.path(), "catalog"));
    let cache = tmp.path().join("cache");
    let (name, _) = store_temporary(store.path(), 42, 25 * HOUR);

    let said = run(tmp.path(), &cache, &["vault", "gc"]).ok().said();
    assert_eq!(said.matches(&name).count(), 1, "{said}");
    assert!(said.contains("(vaults `default`, `sources`)"), "{said}");
}

/// **A store that cannot be read fails the run**, with or without `--yes`. A `file://` url
/// that names no absolute directory is such a store: the listing names the url and the
/// vault and says why, and the error counts it.
#[test]
fn gc_exits_nonzero_when_a_store_cannot_be_read() {
    let tmp = journalism(
        "[vault.default]\nurl = \"file://relative/dir\"\naudience = \"the test suite\"\n",
    );
    let cache = tmp.path().join("cache");

    for args in [&["vault", "gc"][..], &["vault", "gc", "--yes"][..]] {
        let r = run(tmp.path(), &cache, args);
        let said = r.failed().said();
        assert!(
            r.stdout
                .contains("file://relative/dir  (vault `default`)\n  could not be read: "),
            "{args:?}: {said}"
        );
        assert!(said.contains("absolute"), "says why: {args:?}: {said}");
        assert!(
            r.stderr
                .trim_end()
                .ends_with("Error: 1 store could not be read."),
            "{args:?}: {said}"
        );
    }
}

/// A content address is useless for opening. `materialize` gives it a name and an extension.
#[test]
fn materialize_gives_a_cached_artifact_a_name_a_person_can_open() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    write(&tmp.path().join(".gitignore"), b".yidam/vault/\n");
    let digest = cached(tmp.path(), &cache, b"%PDF-1.4 a paper");
    entry(
        tmp.path(),
        "pearl-2009",
        &digest,
        "    media_type: application/pdf\n",
    );

    run(tmp.path(), &cache, &["vault", "materialize"]).ok();
    let at = tmp.path().join(".yidam/vault/pearl-2009/pearl-2009.pdf");
    assert!(at.is_file(), "expected {}", at.display());
    assert_eq!(std::fs::read(&at).unwrap(), b"%PDF-1.4 a paper");
}

/// **The guard.** Writing a licensed document where `git add -A` would stage it is the leak
/// `push` refuses, arriving through the back door.
#[test]
fn materialize_refuses_when_the_destination_is_not_ignored() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    // No .gitignore at all.
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "");

    let said = run(tmp.path(), &cache, &["vault", "materialize"])
        .failed()
        .said();
    assert!(said.contains("not ignored"), "{said}");
    assert!(said.contains("git add -A"), "names the route: {said}");
    assert!(
        !tmp.path().join(".yidam/vault").exists(),
        "nothing may be written"
    );
}

/// A media type nobody listed becomes `.bin` rather than a guess.
#[test]
fn an_unknown_media_type_becomes_bin_rather_than_a_guess() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    write(&tmp.path().join(".gitignore"), b".yidam/vault/\n");
    let digest = cached(tmp.path(), &cache, b"who knows");
    entry(
        tmp.path(),
        "thing",
        &digest,
        "    media_type: application/x-nobody-listed-this\n",
    );
    run(tmp.path(), &cache, &["vault", "materialize"]).ok();
    assert!(tmp.path().join(".yidam/vault/thing/thing.bin").is_file());
}

/// A repository whose `.yidam/vault/` is ignored, so `materialize` may write, and its cache.
fn materializing() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    write(&tmp.path().join(".gitignore"), b".yidam/vault/\n");
    (store, tmp, cache)
}

/// **stdout is the paths, and nothing else (#1643).** Each placed artifact's path, relative to
/// the repository; one the cache lacks is not a line there but a count on stderr, under a blank
/// line.
#[test]
fn materialize_prints_each_placed_path_on_stdout_and_the_counts_on_stderr() {
    let (_store, tmp, cache) = materializing();
    let digest = cached(tmp.path(), &cache, b"%PDF-1.4 a paper");
    entry(
        tmp.path(),
        "pearl-2009",
        &digest,
        "    media_type: application/pdf\n",
    );
    entry(tmp.path(), "rubin-1976", &"ab".repeat(32), "");

    let r = run(tmp.path(), &cache, &["vault", "materialize"]);
    r.ok();
    assert_eq!(r.stdout, ".yidam/vault/pearl-2009/pearl-2009.pdf\n");
    assert_eq!(
        r.stderr,
        "\n1 materialized; 1 not cached (`yidam vault pull` fetches them)\n"
    );
    assert!(
        !tmp.path().join(".yidam/vault/rubin-1976").exists(),
        "nothing is written for an artifact the cache lacks"
    );
}

/// `--entry` places one entry's artifacts and leaves the others alone. One that names no entry
/// is refused and places nothing (#2399): before, it succeeded having placed nothing.
#[test]
fn materialize_entry_places_only_the_entry_named() {
    let (_store, tmp, cache) = materializing();
    let paper = cached(tmp.path(), &cache, b"a paper");
    let data = cached(tmp.path(), &cache, b"a,b\n1,2\n");
    entry(tmp.path(), "paper", &paper, "");
    entry(tmp.path(), "data", &data, "    media_type: text/csv\n");

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "materialize", "--entry", "data"],
    );
    r.ok();
    assert_eq!(r.stdout, ".yidam/vault/data/data.csv\n");
    assert_eq!(
        r.stderr,
        "\n1 materialized; 0 not cached (`yidam vault pull` fetches them)\n"
    );
    assert!(!tmp.path().join(".yidam/vault/paper").exists());

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "materialize", "--entry", "absent"],
    );
    let said = r.failed().said();
    assert!(said.contains("no catalog entry is \"absent\""), "{said}");
}

/// A positional target and a filter narrow `materialize` as they narrow every other form: the
/// target chooses its entry, and `--no-readings` leaves out the text read from it.
#[test]
fn materialize_takes_a_target_and_a_filter() {
    let (_store, tmp, cache) = materializing();
    let paper = cached(tmp.path(), &cache, b"%PDF-1.4 a paper with a reading");
    let text = cached(tmp.path(), &cache, b"the paper's text");
    let other = cached(tmp.path(), &cache, b"a,b\n1,2\n");
    entry(
        tmp.path(),
        "rubin-1974",
        &paper,
        &format!(
            "    media_type: application/pdf\n    text:\n      sha256: {text}\n      \
             extractor: pdftotext\n"
        ),
    );
    entry(tmp.path(), "data", &other, "    media_type: text/csv\n");

    let r = run(
        tmp.path(),
        &cache,
        &["vault", "materialize", "rubin-1974", "--no-readings"],
    );
    r.ok();
    assert_eq!(r.stdout, ".yidam/vault/rubin-1974/rubin-1974.pdf\n");
    assert!(!tmp.path().join(".yidam/vault/data").exists());
}

/// Two PDFs of one entry each get the first eight characters of their digest, and a second run
/// replaces the files the first wrote with the same bytes.
#[test]
fn materialize_names_two_artifacts_of_one_extension_by_digest_and_a_rerun_replaces_them() {
    let (_store, tmp, cache) = materializing();
    let one = cached(tmp.path(), &cache, b"%PDF-1.4 the first");
    let two = cached(tmp.path(), &cache, b"%PDF-1.4 the second one");
    entry(
        tmp.path(),
        "pearl-2009",
        &one,
        &format!(
            "    media_type: application/pdf\n  - sha256: {two}\n    media_type: application/pdf\n"
        ),
    );
    let mut expected = vec![
        format!(".yidam/vault/pearl-2009/pearl-2009-{}.pdf", &one[..8]),
        format!(".yidam/vault/pearl-2009/pearl-2009-{}.pdf", &two[..8]),
    ];
    expected.sort();
    let lines = |stdout: &str| {
        let mut l: Vec<String> = stdout.lines().map(str::to_string).collect();
        l.sort();
        l
    };

    let first = run(tmp.path(), &cache, &["vault", "materialize"]);
    first.ok();
    assert_eq!(lines(&first.stdout), expected);
    let again = run(tmp.path(), &cache, &["vault", "materialize"]);
    again.ok();
    assert_eq!(
        again.stdout, first.stdout,
        "the same paths in the same order"
    );
    assert_eq!(
        again.stderr,
        "\n2 materialized; 0 not cached (`yidam vault pull` fetches them)\n"
    );
    assert_eq!(
        std::fs::read(tmp.path().join(format!(
            ".yidam/vault/pearl-2009/pearl-2009-{}.pdf",
            &two[..8]
        )))
        .unwrap(),
        b"%PDF-1.4 the second one"
    );
}

/// **A cached artifact whose bytes no longer match its digest is not placed (#2164).** The cache
/// still counts it as held, so `pull` fetches nothing; `materialize` re-hashes it, removes the
/// file an earlier run linked to it, names the cache's copy, and fails with `verify`'s remedy.
/// The intact artifact beside it is placed as before.
#[test]
fn materialize_refuses_a_damaged_artifact_and_removes_its_earlier_file() {
    let (_store, tmp, cache) = materializing();
    let paper = cached(tmp.path(), &cache, b"%PDF-1.4 a paper");
    let data = cached(tmp.path(), &cache, b"a,b\n1,2\n");
    entry(
        tmp.path(),
        "paper",
        &paper,
        "    media_type: application/pdf\n",
    );
    entry(tmp.path(), "data", &data, "    media_type: text/csv\n");
    run(tmp.path(), &cache, &["vault", "materialize"]).ok();
    let placed = tmp.path().join(".yidam/vault/paper/paper.pdf");
    assert!(placed.is_file());

    // Damage the cache's copy in place, as a disk fault or a hand edit would.
    let copy = cache.join("sha256").join(&paper[..2]).join(&paper);
    std::fs::write(&copy, b"not the paper").unwrap();

    let r = run(tmp.path(), &cache, &["vault", "materialize"]);
    r.refuted();
    assert_eq!(r.stdout, ".yidam/vault/data/data.csv\n");
    assert!(
        r.stderr.contains(&format!(
            "damaged  {paper}\n         hashes to {}\n         at {}\n         not placed at \
             .yidam/vault/paper/paper.pdf; the copy an earlier run placed there was removed\n",
            {
                use sha2::Digest as _;
                hex::encode(sha2::Sha256::digest(b"not the paper"))
            },
            copy.display()
        )),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains(
            "\n1 materialized; 0 not cached (`yidam vault pull` fetches them); 1 damaged (not \
             placed)\n"
        ),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains(
            "1 cached artifact does not match the name it is filed under. `yidam vault pull \
             --verify`"
        ),
        "{}",
        r.stderr
    );
    assert!(
        !placed.exists(),
        "the damaged bytes are not left under the entry's name"
    );
}

/// The refusal says nothing on stdout and writes nothing, not even the directory it names.
#[test]
fn materialize_refused_prints_no_path_and_writes_nothing() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "");

    let r = run(tmp.path(), &cache, &["vault", "materialize"]);
    r.failed();
    assert_eq!(r.stdout, "");
    assert!(
        r.stderr.contains(
            ".yidam/vault is not ignored by git, and materialized artifacts must never be \
             committable."
        ),
        "{}",
        r.stderr
    );
    assert!(!r.stderr.contains("materialized;"), "{}", r.stderr);
    assert!(!tmp.path().join(".yidam/vault").exists());
}

/// Gives a directory its mode back when dropped, so a test that made it read-only still
/// leaves a temporary directory that can be removed, whether its assertions pass or not.
#[cfg(unix)]
struct ModeRestored(PathBuf, u32);

#[cfg(unix)]
impl Drop for ModeRestored {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(self.1));
    }
}

/// **A materialized file that cannot be replaced is an error, and is never written through
/// (#1916).** A materialized file is a hardlink to the cache's copy. When the entry comes to
/// name another artifact and the old link cannot be removed — here because its directory is
/// read-only — writing the new bytes into the file that is there would write them into the
/// cache, under the other artifact's name.
#[cfg(unix)]
#[test]
fn materialize_fails_naming_a_destination_it_cannot_remove_and_leaves_the_cache_whole() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    write(&tmp.path().join(".gitignore"), b".yidam/vault/\n");
    let was = cached(tmp.path(), &cache, b"what the entry named before\n");
    let now = cached(tmp.path(), &cache, b"what the entry names now\n");
    let media = "    media_type: application/pdf\n";
    entry(tmp.path(), "paper", &was, media);
    run(tmp.path(), &cache, &["vault", "materialize"]).ok();
    let dir = tmp.path().join(".yidam/vault/paper");
    let at = dir.join("paper.pdf");
    let cached_was = cache.join("sha256").join(&was[..2]).join(&was);
    let linked = |p: &Path| {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(p).unwrap();
        (m.dev(), m.ino())
    };
    assert_eq!(
        linked(&at),
        linked(&cached_was),
        "the staging needs the materialized file to be the cache's own"
    );

    entry(tmp.path(), "paper", &now, media);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let _restored = ModeRestored(dir.clone(), 0o755);
    let r = run(tmp.path(), &cache, &["vault", "materialize"]);

    r.failed();
    assert_eq!(r.stdout, "", "a path not placed is not printed");
    // The root the binary resolved may spell the temporary directory differently (`/private/var`
    // against `/var`), so the path is matched from `.yidam` on.
    assert!(
        r.stderr.starts_with("Error: removing /")
            && r.stderr
                .contains("/.yidam/vault/paper/paper.pdf to replace it\n"),
        "names the path: {}",
        r.stderr
    );
    assert!(!r.stderr.contains("materialized;"), "{}", r.stderr);
    use sha2::{Digest, Sha256};
    assert_eq!(
        hex::encode(Sha256::digest(std::fs::read(&cached_was).unwrap())),
        was,
        "the other cached artifact still hashes to its name"
    );
    run(tmp.path(), &cache, &["vault", "verify"]).ok();
}

/// **The REGEN block reads committed files only.** Anything machine-local in it would be drift
/// on every other machine, and `yidam regen --check` runs in CI.
#[test]
fn vault_status_is_the_same_whatever_this_machine_has_cached() {
    let store = tempfile::tempdir().unwrap();
    let tmp = repo(Some(&derived_config(store.path())));
    let cache = tmp.path().join("cache");
    write(
        &tmp.path().join("README.md"),
        b"# c\n\n<!-- REGEN: yidam vault-status\n-->\n_x_\n<!-- /REGEN -->\n",
    );
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "");

    run(tmp.path(), &cache, &["regen", "vault-status"]).ok();
    let with_cache = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(with_cache.contains("1 vault"), "{with_cache}");
    assert!(with_cache.contains("the test suite"), "{with_cache}");

    // An empty cache — a fresh clone — must produce byte-identical output.
    std::fs::remove_dir_all(&cache).unwrap();
    run(tmp.path(), &cache, &["regen", "vault-status"]).ok();
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("README.md")).unwrap(),
        with_cache,
        "the block must not vary with what this machine happens to hold"
    );
}

/// The hyphen costs a person a working-tree change, so the command says so before making it.
///
/// #831, #2445: `yidam vault status` reads, and `yidam vault-status` — one character away —
/// reads too. It prints the block and names on stderr the `yidam regen` that writes it, so a
/// `yidam vault-status > block.md` still gets only the block.
#[test]
fn the_hyphenated_one_reads_and_names_the_regen_that_writes() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
    write(
        &tmp.path().join("README.md"),
        b"# c\n\n<!-- REGEN: yidam vault-status\n-->\n_x_\n<!-- /REGEN -->\n",
    );
    let before = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();

    let r = run(tmp.path(), &cache, &["vault-status"]);
    assert!(
        r.stderr
            .contains("`yidam regen vault-status` refreshes it."),
        "stderr: {}",
        r.stderr
    );
    assert!(
        !r.stdout.contains("refreshes it"),
        "the note belongs on stderr, not in the block: {}",
        r.stdout
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("README.md")).unwrap(),
        before,
        "`vault-status` modified the working tree"
    );

    run(tmp.path(), &cache, &["vault", "status"]).ok();
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("README.md")).unwrap(),
        before,
        "`vault status` modified the working tree"
    );
}

/// A corpus with no vault says so, and says it differently once it has started recording
/// artifacts it has nowhere to put.
#[test]
fn vault_status_distinguishes_no_vault_from_no_vault_and_artifacts() {
    let tmp = repo(None);
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
    write(
        &tmp.path().join("README.md"),
        b"# c\n\n<!-- REGEN: yidam vault-status\n-->\n_x_\n<!-- /REGEN -->\n",
    );
    run(tmp.path(), &cache, &["regen", "vault-status"]).ok();
    assert!(std::fs::read_to_string(tmp.path().join("README.md"))
        .unwrap()
        .contains("No vault configured. Artifacts are kept in the local cache"));

    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "");
    run(tmp.path(), &cache, &["regen", "vault-status"]).ok();
    let said = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(said.contains("1 artifact recorded"), "{said}");
    assert!(
        said.contains("whichever caches happen to hold them"),
        "{said}"
    );
}

/// The block names each store, what it holds, and what routes there.
#[test]
fn vault_status_reports_the_arrangement_per_store() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let tmp = repo(Some(&two_vaults(a.path(), "index", b.path(), "catalog")));
    let cache = tmp.path().join("cache");
    write(
        &tmp.path().join("README.md"),
        b"# c\n\n<!-- REGEN: yidam vault-status\n-->\n_x_\n<!-- /REGEN -->\n",
    );
    let digest = cached(tmp.path(), &cache, b"a paper");
    entry(tmp.path(), "paper", &digest, "    redistributable: true\n");
    index_at(tmp.path(), b"the vectors");
    run(tmp.path(), &cache, &["vault", "push", "--index"]).ok();

    run(tmp.path(), &cache, &["regen", "vault-status"]).ok();
    let said = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(said.contains("2 vaults"), "{said}");
    assert!(said.contains("the sangha only"), "{said}");
    assert!(
        said.contains("1 catalog artifact routed here"),
        "routes the paper to `sources`: {said}"
    );
    assert!(said.contains("- index `"), "names the stored index: {said}");
}
