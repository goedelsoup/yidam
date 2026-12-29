//! `.yidam.toml` pins the template by its commit and names one version, the CLI release.
//!
//! The template had a tag series of its own, a bare `v*`, and the pin a `template` field for
//! it. The series ended at [`LAST_TEMPLATE_TAG`] and nothing writes the field (#2593). What is
//! held here is that both stay that way, and that `release` still names the right layer.
//!
//! Several layers release from one repository — `cli/v*`, `sdk/rust/v*`, `bootstrap/v*`,
//! `editor/v*`, `edit/v*` — and they routinely tag the same commit. `a7aaa5f` carries
//! three of them. So "which tag is nearest?" is the wrong question unless it names a layer:
//! `git describe --tags` at `a7aaa5f` answers `editor/v0.1.0`, and every repository cloned
//! there once recorded a VS Code extension's version as the version of its template.
//!
//! Two places ask it — `provenance.rs` when `yidam clone` writes the manifest, and
//! `mise.yidam.toml`'s `yidam-vendor-update` when a derived repository re-pins itself. The
//! second is the one that lands in a derived repo and is the one nothing here would otherwise
//! compile, so it is discovered rather than named.

use std::path::PathBuf;

use crate::common;
use crate::common::{canonical_repo_root, repo_root};

use common::git::git;

/// The last tag of the template's own series. The template rides `cli/v*` from here on.
const LAST_TEMPLATE_TAG: &str = "v0.26.0";

/// How many tags that series has. They stay, because `YIDAM_REF=v0.2.0` still checks one out.
const TEMPLATE_TAGS: usize = 28;

/// A commit carrying every layer's tag resolves to the release, not to whichever git prefers.
#[test]
fn a_commit_tagged_by_every_layer_still_names_the_release() {
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["config", "user.email", "t@yidam.test"]);
    git(p, &["config", "user.name", "T"]);
    git(p, &["config", "tag.gpgsign", "false"]);
    git(p, &["commit", "-q", "--allow-empty", "-m", "release"]);
    for tag in [
        "v0.1.0",
        "sdk/rust/v0.3.0",
        "bootstrap/v0.4.0",
        "cli/v0.5.0",
        "editor/v0.1.0",
    ] {
        git(p, &["tag", tag]);
    }

    assert_eq!(
        yidam::provenance::Provenance::read(p).release,
        "cli/v0.5.0",
        "the release pin must answer with the cli layer's tag, not with whichever other layer \
         shares the commit"
    );

    // And the unrestricted question gets it wrong here, so this test is about the
    // `--match` and not about `git describe` being obviously right.
    let naive = common::git::out(p, &["describe", "--tags", "HEAD"]);
    assert_ne!(
        naive, "cli/v0.5.0",
        "if the unrestricted form now answers correctly, this fixture no longer reproduces \
         the defect and must be rebuilt rather than deleted"
    );
}

/// Every nearest-tag lookup restricts to one layer's glob, and none asks for the ended series.
///
/// Discovered, not listed. The CLI and `mise.yidam.toml` are the two today; a third would be
/// a third silent way to write another layer's version into the pin.
#[test]
fn every_tag_lookup_is_restricted_to_one_layer_that_still_tags() {
    let root = repo_root();
    let mut checked = 0;
    let mut unrestricted = Vec::new();
    let mut ended = Vec::new();

    let mut files: Vec<PathBuf> = vec![
        root.join("mise.yidam.toml"),
        root.join("mise.toml"),
        root.join("yidam/cli/src/provenance.rs"),
        root.join("sadhana/root/mise.toml"),
    ];
    for entry in walkdir::WalkDir::new(root.join(".github/workflows"))
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() {
            files.push(entry.path().to_path_buf());
        }
    }

    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        // Comments stripped first: three of them *describe* the flag, and a scan that reads
        // prose as code reports the explanation as the defect. Then whitespace collapsed,
        // because the Rust call spans six lines and the shell one spans a single long one —
        // a line-oriented scan can only be right about one of them.
        let code: String = text
            .lines()
            .map(|l| {
                let l = l.trim_start();
                if l.starts_with("//") || l.starts_with('#') {
                    ""
                } else {
                    l
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let code: String = code.split_whitespace().collect::<Vec<_>>().join(" ");

        // The glob the `template` field was filled from. Matched on its own, because the shell
        // helper takes the glob as an argument and its `describe` line never shows one.
        if ["'v[0-9]*'", "\"v[0-9]*\"", "'v*'", "\"v*\""]
            .iter()
            .any(|glob| code.contains(glob))
        {
            ended.push(format!("  {}", f.display()));
        }

        // The shell spelling and the Rust one. Keyed on the subcommand with `--tags`, so
        // prose that merely says "describe" is not read as a lookup.
        let lookups = code
            .match_indices("describe --tags")
            .chain(code.match_indices("\"describe\", \"--tags\""));
        for (i, _) in lookups {
            checked += 1;
            let mut hi = (i + 240).min(code.len());
            while !code.is_char_boundary(hi) {
                hi -= 1;
            }
            if !code[i..hi].contains("--match") {
                let mut lo = i.saturating_sub(80);
                while !code.is_char_boundary(lo) {
                    lo -= 1;
                }
                let snippet: String = code[lo..hi].chars().take(160).collect();
                unrestricted.push(format!("  {}\n      …{snippet}…", f.display()));
            }
        }
    }

    assert!(
        checked >= 2,
        "found {checked} tag lookup(s) — the scan is broken, not the repository"
    );
    assert!(
        unrestricted.is_empty(),
        "{} tag lookup(s) ask whether ANY layer tagged this commit:\n{}\n\nSeveral layers \
         release from one repository and tag the same commit; the answer is whichever git \
         prefers. Restrict with `--match`.",
        unrestricted.len(),
        unrestricted.join("\n")
    );

    assert!(
        ended.is_empty(),
        "these ask for a bare `v*` tag, and that series ended at {LAST_TEMPLATE_TAG}, so the \
         answer goes stale with every release:\n{}",
        ended.join("\n")
    );

    // And `release` is filled with the release glob, in both places.
    let provenance =
        std::fs::read_to_string(root.join("yidam/cli/src/provenance.rs")).expect("provenance.rs");
    assert!(
        provenance.contains("release: describe_nearest(root, RELEASE_TAG_GLOB"),
        "provenance.rs no longer fills `release` from RELEASE_TAG_GLOB"
    );
    let tasks = std::fs::read_to_string(root.join("mise.yidam.toml")).expect("mise.yidam.toml");
    let glob = yidam::provenance::RELEASE_TAG_GLOB;
    assert!(
        tasks
            .lines()
            .any(|l| l.starts_with("release=$(nearest_tag") && l.contains(&format!("'{glob}'"))),
        "yidam-vendor-update no longer fills `release` from the release glob `{glob}`"
    );
}

/// `<tag> <commit>` for every tag matching `glob`, annotated tags peeled.
fn tags(root: &std::path::Path, glob: &str) -> Vec<(String, String)> {
    let format = "--format=%(refname:strip=2) \
                  %(if)%(*objectname)%(then)%(*objectname)%(else)%(objectname)%(end)";
    common::git::out(root, &["tag", "--list", "--sort=v:refname", format, glob])
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(tag, commit)| (tag.to_string(), commit.to_string()))
        .collect()
}

/// The `v*` series is the one `VERSIONING.md` says ended, and each of its tags is on a commit
/// a CLI release also tagged, so no pin and no `YIDAM_REF` loses anything by the ending.
///
/// Read from the tags themselves: `release.sh` refuses the layer, and a tag cut by hand would
/// pass that. Skipped where the checkout has none, as a shallow clone does.
#[test]
fn the_template_series_ended_and_every_tag_in_it_is_a_cli_release() {
    let root = canonical_repo_root();
    for doc in ["VERSIONING.md", "docs/versioning.md"] {
        let text = std::fs::read_to_string(root.join(doc)).expect("a versioning document");
        assert!(
            text.contains(&format!("`{LAST_TEMPLATE_TAG}`")),
            "{doc} no longer says the template's own series ended at {LAST_TEMPLATE_TAG}"
        );
    }

    let series = tags(&root, "v[0-9]*");
    let releases = tags(&root, "cli/v*");
    if series.is_empty() || releases.is_empty() {
        ci_report::skipped_unless_ci(
            "run `git fetch --tags` first: the template's ended tag series is read from the \
             tags, and this checkout has none",
        );
        return;
    }
    assert_eq!(
        (series.last().map(|(t, _)| t.as_str()), series.len()),
        (Some(LAST_TEMPLATE_TAG), TEMPLATE_TAGS),
        "the template's `v*` series ended at {LAST_TEMPLATE_TAG} with {TEMPLATE_TAGS} tags. A \
         prelude change is a `cli/v*` release (VERSIONING.md, Layer 1), and the tags already \
         cut stay, because a `YIDAM_REF` may name one."
    );
    let alone: Vec<&str> = series
        .iter()
        .filter(|(_, commit)| !releases.iter().any(|(_, c)| c == commit))
        .map(|(tag, _)| tag.as_str())
        .collect();
    assert!(
        alone.is_empty(),
        "VERSIONING.md says every `v*` tag shares its commit with a `cli/v*` tag: {alone:?}"
    );
}

/// The keys of `[yidam]`, as the lines between that header and the next table or the end.
fn yidam_keys(manifest: &str) -> Vec<String> {
    let mut keys: Vec<String> = manifest
        .lines()
        .skip_while(|l| l.trim() != "[yidam]")
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with('['))
        .filter_map(|l| l.split_once('='))
        .map(|(k, _)| k.trim().to_string())
        .filter(|k| !k.is_empty() && !k.starts_with('#'))
        .collect();
    keys.sort();
    keys
}

/// `yidam clone` and `yidam-vendor-update` write the same `[yidam]` table.
///
/// The vendor task moves the keys it names in `.yidam.toml` and leaves the rest (#3118), so a
/// field only the CLI writes is one a re-vendor leaves at the old pin's value. It also writes the
/// file where there is none. `cli` was added to both (#1076); this is what keeps the next one from
/// reaching only one. The keys are spelled out, so `template` cannot come back into both at once.
#[test]
fn the_vendor_task_writes_every_key_clone_writes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let clone_keys = yidam_keys(&yidam::provenance::Provenance::read(tmp.path()).render());
    assert_eq!(
        clone_keys,
        ["cli", "commit", "committed", "origin", "release"],
        "a newly written pin has other keys than these. `template` is not one of them: the tag \
         series it named ended at {LAST_TEMPLATE_TAG}"
    );

    let text =
        std::fs::read_to_string(repo_root().join("mise.yidam.toml")).expect("mise.yidam.toml");
    let tasks: toml::Value = toml::from_str(&text).expect("mise.yidam.toml parses");
    let run = tasks["yidam-vendor-update"]["run"]
        .as_str()
        .expect("yidam-vendor-update has a run script");
    let heredoc = run
        .split_once("cat > .yidam.toml <<EOF\n")
        .and_then(|(_, rest)| rest.split_once("\nEOF\n"))
        .map(|(body, _)| body)
        .expect("yidam-vendor-update writes .yidam.toml from a heredoc");

    assert_eq!(
        yidam_keys(heredoc),
        clone_keys,
        "`yidam-vendor-update` and `yidam clone` write different `[yidam]` keys; a re-vendor \
         would drop or invent a field"
    );
    let mut owned: Vec<&str> = run
        .split_once("owned = split(\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(keys, _)| keys.split(' ').collect())
        .expect("yidam-vendor-update names the keys it owns");
    owned.sort_unstable();
    assert_eq!(
        owned, clone_keys,
        "`yidam-vendor-update` moves other keys than `yidam clone` writes"
    );
}

/// Every document that shows a pin shows the keys a pin is written with.
///
/// `directories.md` had no `release` for as long as the field existed, because nothing read the
/// example. The bootstrap skill's is the one a person fills in by hand, with no binary to name,
/// so it alone may leave `cli` out.
#[test]
fn every_documented_pin_shows_the_keys_that_are_written() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let written = yidam_keys(&yidam::provenance::Provenance::read(tmp.path()).render());
    for (doc, by_hand) in [
        ("VERSIONING.md", false),
        ("docs/versioning.md", false),
        ("docs/configuration.md", false),
        ("yidam/prelude/guidelines/directories.md", false),
        ("yidam/prelude/skills/bootstrap.md", true),
    ] {
        let text = std::fs::read_to_string(repo_root().join(doc))
            .unwrap_or_else(|e| panic!("{doc} is unreadable ({e})"));
        let example = text
            .split_once("```toml\n[yidam]\n")
            .and_then(|(_, rest)| rest.split_once("```"))
            .map(|(body, _)| yidam_keys(&format!("[yidam]\n{body}")))
            .unwrap_or_else(|| panic!("{doc} no longer shows a `[yidam]` table"));
        let expected: Vec<&String> = written
            .iter()
            .filter(|k| !(by_hand && *k == "cli"))
            .collect();
        assert_eq!(
            example.iter().collect::<Vec<_>>(),
            expected,
            "{doc} shows a pin with other keys than `yidam clone` writes"
        );
    }
}
