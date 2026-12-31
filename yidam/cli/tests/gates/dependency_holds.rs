//! A dependency that must not move, and the thing that stops it.
//!
//! `.github/dependabot.yml` carried four `ignore` entries. #668 gave the fourth
//! (`dtolnay/rust-toolchain`) a gate in `toolchain_pins.rs`; #904 is the other three —
//! `fastembed`, the three `arrow-*`, and `@types/vscode` — each held by nothing but the
//! comment above it. (#1287 removed lancedb, which was the only reason arrow was held, and
//! with it the arrow gate and its `ignore`.) The fastembed block says why that is not enough, about its own earlier
//! self: *"That argument was written in a comment one line above the dependency, and a bump
//! took the dependency to 6 anyway — comments are not a mechanism."* Moving the comment from
//! above the dependency to above the `ignore` is a better place for it and the same mechanism.
//!
//! **This file does not gate the `ignore` entries.** Asserting one is present would make
//! dependabot's configuration the thing that holds the constraint, and dependabot is not a
//! gate: it proposes, CI decides. Each test here reads the constraint's *own* two sides and
//! compares them, so a bump that breaks one is red whether it arrived from the `actions` group,
//! from a person, or from a merge. The `ignore` then stops being load-bearing and becomes what
//! it is good at — not opening the pull request every Monday.
//!
//! #945 added a fifth, on the typescript major, and the same rule applies: the ignore stops a
//! weekly proposal, and [`every_editor_type_checks_with_one_typescript_major`] is the hold.
//!
//! #536 removed the fastembed `ignore`: the hold resolved when transformers.js moved into the
//! same space, and a proposed fastembed major is now a measurement to run, not a known-bad bump
//! to suppress. The gate stayed, and gained its other half — see
//! [`every_conforming_parity_runtime_is_the_major_its_lockfile_resolves`].
//!
//! Three things are gated about the configuration itself. That it is not stale: see
//! [`every_dependabot_ignore_names_something_that_exists`] — an `ignore` for a dependency
//! nobody declares any more reads as a hold and holds nothing. That it is not
//! incomplete: see [`every_lockfile_is_one_dependabot_resolves_or_has_no_registry_dependency`]
//! — a lockfile no entry names is one nobody maintains, and it looks exactly like one that is.
//! And that it does not hide a decision in a batch: see
//! [`no_dependabot_group_takes_a_crate_the_cli_pins_exactly`].

use crate::common;
use crate::common::repo_root;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn read(rel: &str) -> String {
    let p = repo_root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} unreadable: {e}", p.display()))
}

/// The major of a version or a range: `~1.90.0`, `^4`, `53.4.1` → `1`, `4`, `53`.
fn major(spec: &str) -> u64 {
    let digits: String = spec
        .trim_start_matches(['~', '^', '=', '>', '<', 'v', ' '])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("`{spec}` has no leading version number"))
}

/// `major.minor` of a version or a range, as a pair.
fn major_minor(spec: &str) -> (u64, u64) {
    let cleaned = spec.trim_start_matches(['~', '^', '=', '>', '<', 'v', ' ']);
    let mut parts = cleaned.split('.');
    let maj = major(cleaned);
    let min = parts
        .nth(1)
        .and_then(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .ok()
        })
        .unwrap_or_else(|| panic!("`{spec}` names no minor version"));
    (maj, min)
}

// ── the lockfile ──────────────────────────────────────────────────────────────

/// One `[[package]]` stanza of a `Cargo.lock`.
struct Locked {
    version: String,
}

/// Every package in `yidam/cli/Cargo.lock`, by name, to the versions resolved for it.
///
/// A name with more than one entry is a duplicated crate: two majors of the same library
/// compiled into one binary.
fn locked_packages() -> BTreeMap<String, Vec<Locked>> {
    let lock: toml::Value =
        toml::from_str(&read("yidam/cli/Cargo.lock")).expect("yidam/cli/Cargo.lock is not TOML");
    let mut out: BTreeMap<String, Vec<Locked>> = BTreeMap::new();
    for pkg in lock["package"]
        .as_array()
        .expect("Cargo.lock declares no packages")
    {
        let name = pkg["name"].as_str().expect("a package with no name");
        let version = pkg["version"].as_str().expect("a package with no version");
        out.entry(name.to_string()).or_default().push(Locked {
            version: version.to_string(),
        });
    }
    out
}

// ── the embedding reference is the runtime that recorded it ───────────────────

/// Every `embed_config` fixture, by file name, parsed.
fn embed_fixtures() -> Vec<(String, toml::Value)> {
    let dir = repo_root().join("yidam/sdks/parity/fixtures/embed_config");
    let mut fixtures: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{} unreadable: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    fixtures.sort();
    assert!(
        !fixtures.is_empty(),
        "no embed_config fixtures in {}; this test is reading the wrong tree",
        dir.display()
    );
    fixtures
        .iter()
        .map(|f| {
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            let fx = toml::from_str(
                &std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{name} unreadable: {e}")),
            )
            .unwrap_or_else(|e| panic!("{name} is not TOML: {e}"));
            (name, fx)
        })
        .collect()
}

/// The runtime that recorded the parity prefix is the one this workspace resolves.
///
/// `yidam/sdks/parity/fixtures/embed_config/` holds eight normalized dimensions that three
/// runtimes must agree on to 1e-5. A major bump on the runtime that recorded them can move them:
/// fastembed 4 → 6 took `ort` rc.12 → rc.13, which skips the bundled ONNX Runtime ahead four
/// versions, and answered ~3e-4 differently. transformers.js then still agreed with 4.9.1, so
/// the bump moved the *Rust reference* out of the space the other two shared, and re-recording
/// the fixture would have relabelled the outlier as the reference (#536).
///
/// None of that was checkable, because the fixture recorded eight floats and not what produced
/// them. It now records `reference = { runtime, version }`, and this compares that major
/// against the version the lockfile resolves — so the bump is red here, on every PR, rather
/// than red only in `embed_config_parity`, which needs `YIDAM_EMBED_PARITY=1` and model weights
/// and does not run on a pull request at all.
///
/// Patch and minor releases within the major are wanted and pass.
#[test]
fn every_parity_reference_runtime_is_the_major_the_lockfile_resolves() {
    let packages = locked_packages();
    for (name, fx) in embed_fixtures() {
        let reference = fx["expected"].get("reference").unwrap_or_else(|| {
            panic!(
                "{name} records a `prefix` and not what produced it. Eight floats with no \
                 provenance cannot be compared against anything: add \
                 `reference = {{ runtime = \"…\", version = \"…\" }}` under `[expected]` \
                 naming the runtime the numbers were recorded from."
            )
        });
        let runtime = reference["runtime"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: reference.runtime is not a string"));
        let recorded = reference["version"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: reference.version is not a string"));

        let resolved = packages
            .get(runtime)
            .and_then(|v| v.first())
            .unwrap_or_else(|| {
                panic!(
                    "{name} names `{runtime}` as the runtime that recorded its prefix and \
                     yidam/cli/Cargo.lock resolves no such crate. Either the reference moved \
                     to another library — in which case these numbers were recorded by \
                     something that is no longer here — or the name is a typo."
                )
            });

        assert_eq!(
            major(recorded),
            major(&resolved.version),
            "{name} records its prefix from {runtime} {recorded} and this workspace resolves \
             {runtime} {}. A major bump on the reference runtime can be a different embedding \
             space: the eight dimensions in that fixture are the ones the TypeScript and \
             Python runners are held to, and they were measured somewhere else. Run \
             `mise run embed-parity` under the bump; if the prefix moved, move the fixture \
             and every `conforming` runtime together, deliberately (#536).",
            resolved.version,
        );
    }
}

/// Every runtime the fixture says conforms is the major its lockfile resolves.
///
/// The other half of the hold above, and the half #536 was decided on. The reference is only a
/// reference while the runtimes held to it still answer the same way, and transformers.js
/// moves its own ONNX Runtime: 3.8.1 bundles 1.21 and agreed with fastembed 4.9.1; 4.3.0
/// bundles 1.30 and agrees with fastembed 7.1.0 instead. It is a `devDependency` of the
/// TypeScript SDK, used by nothing but `embed_parity.test.ts`, which no pull request runs — so
/// the npm group bumping it a major was exactly as silent as the cargo group bumping fastembed.
///
/// `sentence-transformers` is not in `conforming` and is not checked here: it cannot load
/// `model_file`, runs fp32 weights under `known_delta`, and is ~1e-2 away from any ONNX answer.
#[test]
fn every_conforming_parity_runtime_is_the_major_its_lockfile_resolves() {
    // Where each runtime a fixture may name is locked. A name not here is a runtime nobody
    // taught this test to find, and failing on it is the point — a `conforming` entry this test
    // skips is one nothing holds.
    let lockfiles: BTreeMap<&str, &str> = [(
        "@huggingface/transformers",
        "yidam/sdks/typescript/package-lock.json",
    )]
    .into();

    let mut checked = 0;
    for (name, fx) in embed_fixtures() {
        let Some(conforming) = fx["expected"].get("conforming") else {
            continue;
        };
        let conforming = conforming
            .as_table()
            .unwrap_or_else(|| panic!("{name}: `conforming` is not a table of runtime = version"));
        for (runtime, recorded) in conforming {
            let recorded = recorded
                .as_str()
                .unwrap_or_else(|| panic!("{name}: conforming.\"{runtime}\" is not a string"));
            let lock = lockfiles.get(runtime.as_str()).unwrap_or_else(|| {
                panic!(
                    "{name} says `{runtime}` conforms and this test does not know which \
                     lockfile resolves it. Add it to `lockfiles` above."
                )
            });
            let lock_json: serde_json::Value = serde_json::from_str(&read(lock))
                .unwrap_or_else(|e| panic!("{lock} is not JSON: {e}"));
            let resolved = lock_json["packages"][format!("node_modules/{runtime}")]["version"]
                .as_str()
                .unwrap_or_else(|| panic!("{lock} resolves no `{runtime}`"));
            assert_eq!(
                major(recorded),
                major(resolved),
                "{name} records `{runtime}` {recorded} as conforming to its prefix and {lock} \
                 resolves {resolved}. transformers.js bundles its own ONNX Runtime, and the \
                 quantized kernels have already answered ~3e-4 differently across one such \
                 move. Run `mise run embed-parity` under the bump before taking it (#536).",
            );
            checked += 1;
        }
    }
    assert!(
        checked > 0,
        "no embed_config fixture names a `conforming` runtime, so this checked nothing"
    );
}

// ── the extension's types follow the floor it declares ───────────────────────

/// `@types/vscode` names the minor that `engines.vscode` declares, and cannot float past it.
///
/// The types follow the floor, not the registry: vsce refuses to package an extension whose
/// types are newer than the `engines.vscode` it declares, and the npm group bumped them to
/// 1.138 against a floor of 1.90. Green on every pull request, because `ci (vscode)` packages
/// nothing, and red on the first `editor/v*` tag — after the merge, on the release path.
///
/// Two halves. The minors must match, which is the comparison nobody was making. And the range
/// must be tilde or exact, because `^1.90.0` lets `npm install` float the types to 1.x on its
/// own, with no bump to review and no pull request to ignore — the range itself would be the
/// thing that breaks the tag.
#[test]
fn the_extension_types_name_the_floor_the_extension_declares() {
    let pkg: serde_json::Value = serde_json::from_str(&read("yidam/editors/vscode/package.json"))
        .expect("the extension's package.json is not JSON");

    let floor = pkg["engines"]["vscode"]
        .as_str()
        .expect("the extension declares no engines.vscode");
    let types = pkg["devDependencies"]["@types/vscode"]
        .as_str()
        .expect("the extension declares no @types/vscode");

    assert_eq!(
        major_minor(types),
        major_minor(floor),
        "the extension declares engines.vscode {floor} and @types/vscode {types}. vsce refuses \
         to package types newer than the declared floor, and the job that would catch it \
         (`ci (vscode)`) packages nothing on a pull request — so this reads as green until an \
         `editor/v*` tag. Raising the types is the decision to drop every VS Code older than \
         them, which means raising engines.vscode in the same change."
    );
    assert!(
        types.starts_with('~') || types.starts_with(char::is_numeric),
        "@types/vscode is `{types}`. A caret lets npm resolve any 1.x, so the types can pass \
         the floor with no bump to review and nothing in the diff — the range would be the \
         failure. Tilde, so only patches move."
    );
}

/// The extension, the web editor and the docs site compile with the same TypeScript major.
///
/// The docs site and the web editor type-check with `@astrojs/check`, whose peer range stops
/// at `^6`. The extension has no astro, so a grouped dependabot bump took it to 7 on its own,
/// and the repository had two TypeScript majors in two editors that share a reader, a lint
/// config and a review (#945). Nothing broke, which is the point: the next person to move a
/// shared pattern between them finds out which compiler they were on from the error.
///
/// Two halves per project — the lockfile resolves the major the range declares, so a stale
/// lock is not read as agreement — and then one major across all three. Moving to 7 is a
/// change to all three in one pull request, once `@astrojs/check` allows it.
#[test]
fn every_editor_type_checks_with_one_typescript_major() {
    const PROJECTS: [&str; 3] = [
        "yidam/editors/vscode",
        "yidam/editors/web",
        "yidam/web/docs",
    ];

    let mut majors = BTreeMap::new();
    for dir in PROJECTS {
        let pkg: serde_json::Value = serde_json::from_str(&read(&format!("{dir}/package.json")))
            .unwrap_or_else(|e| panic!("{dir}/package.json is not JSON: {e}"));
        let declared = pkg["devDependencies"]["typescript"]
            .as_str()
            .or_else(|| pkg["dependencies"]["typescript"].as_str())
            .unwrap_or_else(|| panic!("{dir} declares no typescript"));

        let lock: serde_json::Value =
            serde_json::from_str(&read(&format!("{dir}/package-lock.json")))
                .unwrap_or_else(|e| panic!("{dir}/package-lock.json is not JSON: {e}"));
        let locked = lock["packages"]["node_modules/typescript"]["version"]
            .as_str()
            .unwrap_or_else(|| panic!("{dir}/package-lock.json resolves no typescript"));

        assert_eq!(
            major(locked),
            major(declared),
            "{dir} declares typescript {declared} and its lockfile resolves {locked}. Run \
             `npm install` there; until then the declared range is not what compiles."
        );
        majors.insert(dir, major(declared));
    }

    // The fourth compiler: `mise run ts-typecheck` checks the SDK and the domain packages with
    // a per-task pin rather than a package.json, so no lockfile and no dependabot group sees it
    // (#1646). Held to the same major, so a type the editors accept is one the SDK's check does.
    let mise: toml::Table = read("mise.toml")
        .parse()
        .unwrap_or_else(|e| panic!("mise.toml is not TOML: {e}"));
    let pinned = mise["tasks"]["ts-typecheck"]["tools"]["npm:typescript"]
        .as_str()
        .expect("[tasks.ts-typecheck] pins no `npm:typescript` in its `tools`");
    majors.insert("mise.toml [tasks.ts-typecheck]", major(pinned));

    let distinct: std::collections::BTreeSet<_> = majors.values().collect();
    assert!(
        distinct.len() == 1,
        "the editors compile with different TypeScript majors: {majors:?}. The docs site and \
         the web editor are held at `@astrojs/check`'s peer range; the extension follows them, \
         so a major moves in all three package.json files and the `ts-typecheck` pin in \
         mise.toml in one change, not in one dependabot group at a time."
    );
}

// ── the configuration is neither stale nor incomplete ─────────────────────────

/// Every `ignore` in `.github/dependabot.yml` names something this repository still has.
///
/// The only thing here that gates the configuration rather than a constraint, and it gates the
/// opposite direction: not *"the hold is present"* but *"the hold is about something real"*.
/// An `ignore` on a dependency that was removed or renamed is indistinguishable from one doing
/// work — it sits in the file reading like a decision, and the next person to look for what
/// holds a version finds it and stops there.
#[test]
fn every_dependabot_ignore_names_something_that_exists() {
    let config: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(&read(".github/dependabot.yml"))
            .expect("dependabot.yml is not YAML");
    let updates = config["updates"]
        .as_sequence()
        .expect("dependabot.yml declares no `updates`");

    let mut checked = 0;
    let mut dangling = Vec::new();
    for entry in updates {
        let ecosystem = entry["package-ecosystem"].as_str().unwrap_or("");
        let directory = entry["directory"].as_str().unwrap_or("/");
        let empty = Vec::new();
        for rule in entry["ignore"].as_sequence().unwrap_or(&empty) {
            let Some(name) = rule["dependency-name"].as_str() else {
                continue;
            };
            checked += 1;
            // Where that ecosystem states its dependencies. For actions it is not a manifest
            // at all — the `uses:` lines are the declaration.
            let (haystack, what) = match ecosystem {
                "cargo" => (
                    read(&format!("{}/Cargo.toml", directory.trim_matches('/'))),
                    "Cargo.toml",
                ),
                "npm" => (
                    read(&format!("{}/package.json", directory.trim_matches('/'))),
                    "package.json",
                ),
                "github-actions" => {
                    let mut all = String::new();
                    for f in workflow_files() {
                        all.push_str(&std::fs::read_to_string(&f).unwrap_or_default());
                    }
                    (all, "any workflow's `uses:`")
                }
                other => panic!(
                    "dependabot.yml configures the `{other}` ecosystem and this test does not \
                     know where that one declares its dependencies, so its ignores are \
                     unchecked. Teach it, or the next stale hold in `{other}` is invisible."
                ),
            };
            if !haystack.contains(name) {
                dangling.push(format!(
                    "  {ecosystem} {directory}: `{name}` is in no {what}"
                ));
            }
        }
    }

    assert!(
        checked >= 5,
        "only {checked} ignore rules found in dependabot.yml. There are three holds — one is \
         repeated in three npm entries — so a count this low means the file was read wrong or a \
         hold was dropped without its reason going with it. (#1287 removed the fourth, the \
         arrow major lancedb pinned.)"
    );
    assert!(
        dangling.is_empty(),
        "these `ignore` entries hold nothing — the dependency is not declared where that \
         ecosystem declares them:\n{}\nA stale hold reads exactly like a live one.",
        dangling.join("\n")
    );
}

/// Every tracked lockfile is in a directory some dependabot entry names, or its manifest has
/// no registry dependency for dependabot to propose.
///
/// The configuration's other direction from the test above. An ecosystem entry resolves the
/// directories it names and nothing else, so a lockfile outside them drifts with nothing
/// reporting it — and the file gives no sign of it, because the entries it does have look
/// complete. #945 counted six entries over nineteen JS projects.
///
/// The exemption is cargo-only and checked rather than listed: a crate whose every dependency
/// is a `path` has nothing on a registry, so the entry for whatever it points at moves its
/// lock. That is the fourteen domain crates, which reach the parity testkit and nothing else.
/// The moment one takes a registry dependency, it needs an entry and this is red. npm gets no
/// such exemption — a `package.json` with no dependencies has no lockfile to track. Nor does
/// uv: every Python package here takes `pytest` from a registry.
///
/// A lockfile format this does not list is one it cannot miss. `uv.lock` was that until #3355:
/// fifteen of them, named by no entry, and 44 open alerts in one before anybody looked.
#[test]
fn every_lockfile_is_one_dependabot_resolves_or_has_no_registry_dependency() {
    let config: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(&read(".github/dependabot.yml"))
            .expect("dependabot.yml is not YAML");
    let updates = config["updates"]
        .as_sequence()
        .expect("dependabot.yml declares no `updates`");

    // (lockfile name, directory patterns) for each entry that keeps a lockfile.
    let mut covered: Vec<(&str, Vec<String>)> = Vec::new();
    for entry in updates {
        let lockfile = match entry["package-ecosystem"].as_str().unwrap_or("") {
            "cargo" => "Cargo.lock",
            "npm" => "package-lock.json",
            "uv" => "uv.lock",
            _ => continue,
        };
        let mut dirs: Vec<String> = entry["directory"]
            .as_str()
            .map(String::from)
            .into_iter()
            .collect();
        for d in entry["directories"].as_sequence().into_iter().flatten() {
            dirs.extend(d.as_str().map(String::from));
        }
        covered.push((lockfile, dirs));
    }

    let tracked: Vec<String> = ["*Cargo.lock", "*package-lock.json", "*uv.lock"]
        .iter()
        .flat_map(|spec| common::tracked_under(&repo_root(), spec))
        .collect();

    let mut seen = 0;
    let mut exempt = 0;
    let mut orphaned = Vec::new();
    for path in &tracked {
        seen += 1;
        let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
        let dir = format!("/{dir}");
        let is_covered = covered.iter().any(|(lockfile, patterns)| {
            *lockfile == file && patterns.iter().any(|p| directory_matches(p, &dir))
        });
        if is_covered {
            continue;
        }
        if file == "Cargo.lock" && only_path_dependencies(&format!("{}/Cargo.toml", &dir[1..])) {
            exempt += 1;
            continue;
        }
        orphaned.push(format!("  {path}"));
    }

    assert!(
        seen >= 50,
        "git ls-files found only {seen} lockfiles. There are over fifty — five cargo \
         workspaces and fourteen domain crates, fifteen TypeScript packages, two editors and \
         the docs, and fifteen Python packages — so the listing went wrong, and a coverage \
         check over nothing passes."
    );
    assert!(
        exempt > 0,
        "no lockfile used the path-only exemption, and the fourteen domain crates are what it \
         exists for. Either they gained entries — then drop the exemption and its comment in \
         dependabot.yml — or the manifest check stopped reading them."
    );
    assert!(
        orphaned.is_empty(),
        "these lockfiles are in no directory a dependabot entry names, and declare registry \
         dependencies, so nothing proposes their updates:\n{}\nName the directory in \
         `.github/dependabot.yml` — a `directories` glob with `group-by: dependency-name` if it \
         is one of a family — or remove the registry dependency.",
        orphaned.join("\n")
    );
}

/// Whether a dependabot directory pattern names `dir`. `*` is one path segment, which is all
/// the configuration uses; a pattern this does not understand matches nothing and shows up as
/// an orphaned lockfile, not as a silent pass.
fn directory_matches(pattern: &str, dir: &str) -> bool {
    let p: Vec<&str> = pattern.trim_end_matches('/').split('/').collect();
    let d: Vec<&str> = dir.trim_end_matches('/').split('/').collect();
    p.len() == d.len() && p.iter().zip(&d).all(|(p, d)| *p == "*" || p == d)
}

/// Whether every dependency in a `Cargo.toml` — normal, dev and build — is a `path`.
fn only_path_dependencies(manifest: &str) -> bool {
    let table: toml::Table = read(manifest)
        .parse()
        .unwrap_or_else(|e| panic!("{manifest} is not TOML: {e}"));
    ["dependencies", "dev-dependencies", "build-dependencies"]
        .iter()
        .filter_map(|k| table.get(*k).and_then(toml::Value::as_table))
        .flat_map(|deps| deps.values())
        .all(|spec| spec.get("path").is_some())
}

/// Every crate `yidam/cli/Cargo.toml` pins with `=`, from each dependency table it has.
fn exactly_pinned_crates() -> Vec<String> {
    fn collect(table: &toml::Table, out: &mut Vec<String>) {
        for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
            for (name, spec) in table
                .get(kind)
                .and_then(toml::Value::as_table)
                .into_iter()
                .flatten()
            {
                let version = spec.as_str().or_else(|| spec.get("version")?.as_str());
                if version.is_some_and(|v| v.trim_start().starts_with('=')) {
                    let package = spec.get("package").and_then(toml::Value::as_str);
                    out.push(package.unwrap_or(name).to_string());
                }
            }
        }
    }
    let manifest: toml::Table = read("yidam/cli/Cargo.toml")
        .parse()
        .unwrap_or_else(|e| panic!("yidam/cli/Cargo.toml is not TOML: {e}"));
    let mut out = Vec::new();
    collect(&manifest, &mut out);
    let targets = manifest.get("target").and_then(toml::Value::as_table);
    for table in targets.into_iter().flat_map(|t| t.values()) {
        collect(table.as_table().expect("a target table"), &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Whether a dependabot name pattern matches a crate. `*` is any run of characters.
fn name_matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == name,
        Some((head, rest)) => name.strip_prefix(head).is_some_and(|tail| {
            tail.char_indices()
                .map(|(at, _)| at)
                .chain([tail.len()])
                .any(|at| name_matches(rest, &tail[at..]))
        }),
    }
}

/// No dependabot group takes a crate that `yidam/cli/Cargo.toml` pins with `=`.
///
/// An exact pin says that moving it is a decision about that crate, and the manifest says which
/// one. Inside a grouped pull request the move is one line of a dozen: `ml-kem`, pinned because
/// nobody has audited it, went from 0.3.7 to 0.3.8 beside twelve others (#3203). Dependabot
/// still proposes a crate its group excludes, in a pull request of its own.
#[test]
fn no_dependabot_group_takes_a_crate_the_cli_pins_exactly() {
    let config: yidam_core::yaml::Value =
        yidam_core::yaml::from_str(&read(".github/dependabot.yml"))
            .expect("dependabot.yml is not YAML");
    let pinned = exactly_pinned_crates();
    assert!(
        pinned.iter().any(|c| c == "ml-kem"),
        "yidam/cli/Cargo.toml pins {pinned:?} exactly, and `ml-kem` is not among them. Either \
         its pin went without the reason above it, or this test stopped reading the manifest."
    );

    let names = |v: &yidam_core::yaml::Value| -> Vec<String> {
        let names = v.as_sequence().into_iter().flatten();
        names.filter_map(|p| p.as_str().map(String::from)).collect()
    };
    let mut groups = 0;
    let mut batched = Vec::new();
    for entry in config["updates"].as_sequence().into_iter().flatten() {
        let mut dirs = names(&entry["directories"]);
        dirs.extend(entry["directory"].as_str().map(String::from));
        if entry["package-ecosystem"].as_str() != Some("cargo")
            || !dirs.iter().any(|d| directory_matches(d, "/yidam/cli"))
        {
            continue;
        }
        for (group, rules) in entry["groups"].as_mapping().into_iter().flatten() {
            groups += 1;
            let (takes, leaves) = (names(&rules["patterns"]), names(&rules["exclude-patterns"]));
            for name in &pinned {
                // A group with no `patterns` takes every dependency its other rules allow.
                let taken = takes.is_empty() || takes.iter().any(|p| name_matches(p, name));
                if taken && !leaves.iter().any(|p| name_matches(p, name)) {
                    batched.push(format!("  {}: `{name}`", group.as_str().unwrap_or("?")));
                }
            }
        }
    }

    assert!(
        groups > 0,
        "no cargo entry of dependabot.yml groups updates for /yidam/cli, so this checked nothing"
    );
    assert!(
        batched.is_empty(),
        "these dependabot groups take a crate that yidam/cli/Cargo.toml pins with `=`:\n{}\n\
         Moving an exact pin is a decision about that crate, and a grouped pull request hides \
         it. Name it under the group's `exclude-patterns` in `.github/dependabot.yml`, and keep \
         `open-pull-requests-limit` high enough for the group and each crate it leaves out.",
        batched.join("\n")
    );
}

/// Every `.yml` under `.github/`, workflows and all.
fn workflow_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "yml") {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(&repo_root().join(".github"), &mut out);
    out.sort();
    out
}

// ── reqwest decodes nothing ───────────────────────────────────────────────────

/// reqwest's decoding features stay off, so no client here rewrites the bytes a server sends.
///
/// Each of `gzip`, `deflate`, `brotli` and `zstd` makes every `reqwest::Client` this crate
/// builds send `Accept-Encoding` and decode the answer, unless that call site opts out. A vault
/// GET or a bundle download decoded like that holds bytes that are not the ones stored, under
/// a digest of the wrong thing. The catalog transport asks for gzip by hand and decodes it
/// with `flate2` (#1603), and that is the only decoding there is. Read from both sides: the
/// manifest names none of the four, and the lockfile resolves `async-compression`, which all
/// four pull, nowhere — so a dependency turning one on through feature unification is red too.
#[test]
fn reqwest_decodes_no_response_body() {
    let manifest: toml::Value =
        toml::from_str(&read("yidam/cli/Cargo.toml")).expect("yidam/cli/Cargo.toml is not TOML");
    let features: Vec<&str> = manifest["dependencies"]["reqwest"]["features"]
        .as_array()
        .expect("the reqwest dependency names its features")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    for decoding in ["gzip", "deflate", "brotli", "zstd"] {
        assert!(
            !features.contains(&decoding),
            "yidam/cli/Cargo.toml turns on reqwest's `{decoding}`, which decodes the body of every \
             client here. A vault or bundle download must be the stored bytes exactly: decode in \
             the one transport that needs it, as cmd/catalog/transport.rs does for gzip (#1603)."
        );
    }
    assert!(
        !locked_packages().contains_key("async-compression"),
        "yidam/cli/Cargo.lock resolves async-compression, so some dependency turns on a reqwest \
         decoding feature and every client here decodes the bytes a server sends (#1603)."
    );
}

/// The package a line of TypeScript imports from a registry, for each import on it.
///
/// `from 'yaml'`, `import 'yaml'` and `import('yaml')` name `yaml`; `@scope/name/sub` names
/// `@scope/name`. A relative path and a `node:` builtin name nothing that needs declaring.
fn imported_packages(line: &str) -> Vec<String> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for keyword in ["from", "import"] {
        for (at, _) in line.match_indices(keyword) {
            let rest = line[at + keyword.len()..]
                .trim_start()
                .trim_start_matches('(')
                .trim_start();
            let Some(quote) = rest.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
                continue;
            };
            let Some(spec) = rest[1..].split(quote).next() else {
                continue;
            };
            if spec.is_empty() || spec.starts_with(['.', '/']) || spec.starts_with("node:") {
                continue;
            }
            let segments = if spec.starts_with('@') { 2 } else { 1 };
            out.push(spec.split('/').take(segments).collect::<Vec<_>>().join("/"));
        }
    }
    out
}

/// Every package a TypeScript library's source imports is one it declares under
/// `dependencies`.
///
/// `@yidam/core` imported `yaml` from `src/corpus.ts` and `src/ontology.ts` and declared it
/// under `devDependencies` (#1681). The package's own suite cannot see that: `npm ci` installs
/// both tables, so the import resolves in every run here. It fails in the one place nothing
/// runs — a consumer's install, which gets `dependencies` and nothing else, and then dies on
/// `ERR_MODULE_NOT_FOUND` at the first `import '@yidam/core'`.
///
/// The SDK and the fourteen domain packages, because each `exports` its `src/` directly: what
/// a source file imports is what a consumer loads. Tests import `vitest` and `smol-toml` from
/// `tests/`, which is why those two stay where they are.
#[test]
fn every_package_a_library_source_file_imports_is_a_runtime_dependency() {
    let root = repo_root();
    let manifests: Vec<String> = ["yidam/sdks/*package.json", "yidam/domains/*package.json"]
        .iter()
        .flat_map(|spec| common::tracked_under(&root, spec))
        .collect();

    let mut imports = 0;
    let mut undeclared = Vec::new();
    for manifest in &manifests {
        let dir = manifest.rsplit_once('/').map_or("", |(dir, _)| dir);
        let pkg: serde_json::Value = serde_json::from_str(&read(manifest))
            .unwrap_or_else(|e| panic!("{manifest} is not JSON: {e}"));
        for file in common::tracked_under(&root, &format!("{dir}/src/*.ts")) {
            for (n, line) in read(&file).lines().enumerate() {
                for package in imported_packages(line) {
                    imports += 1;
                    if pkg["dependencies"].get(&package).is_none() {
                        undeclared.push(format!("  {file}:{} imports `{package}`", n + 1));
                    }
                }
            }
        }
    }

    assert!(
        manifests.len() >= 15,
        "git ls-files found {} package.json files under yidam/sdks and yidam/domains. There \
         are fifteen — the SDK and fourteen domains — so the listing went wrong.",
        manifests.len()
    );
    assert!(
        imports > 0,
        "no source file under yidam/sdks or yidam/domains imported a registry package, and \
         `@yidam/core` imports `yaml` twice. The scan stopped reading imports, and a check \
         over none of them passes."
    );
    assert!(
        undeclared.is_empty(),
        "these source files import a package their own package.json does not list under \
         `dependencies`:\n{}\nA consumer's install omits `devDependencies`, so the import \
         resolves in this repository's test run and nowhere else. Move the package to \
         `dependencies` and refresh the lockfile.",
        undeclared.join("\n")
    );
}
