//! Captures the commit this binary was built from, for the report handshake.
//!
//! A consumer of `--format json` is versioned independently of the binary a given
//! repository pins in `.yidam.toml`. `format_version` tells it whether it can parse the
//! envelope; this tells it *which* yidam produced the answer, which is what makes a bug
//! report actionable and a skew diagnosable.
//!
//! Best-effort by construction. A build from a tarball, a vendored crate, or a dirty tree
//! has no commit to report, and `unknown` is the honest answer — the field is never
//! guessed and never omitted, so a consumer can distinguish "not recorded" from "absent".

mod head_watch;

use std::fmt::Write as _;
use std::process::Command;

/// `css` with every `/* … */` removed, so a rule named in prose is not read as a rule.
fn without_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(open) = rest.find("/*") {
        out.push_str(&rest[..open]);
        rest = rest[open + 2..]
            .split_once("*/")
            .map_or("", |(_, after)| after);
    }
    out.push_str(rest);
    out
}

/// The design system, concatenated into one string the binary can embed.
///
/// `export --format web` writes a self-contained artifact — it is opened over `file://` and
/// must carry its own styling — so the CLI cannot `@import` the token files at runtime the
/// way the docs site does. Before #465 that constraint was met by retyping a subset of the
/// palette into `assets/web/main.css`, where ten of twenty-four values drifted and two
/// evidence-tag colour families ended up transposed.
///
/// So the concatenation happens here instead, and **the order comes from the `@import` list
/// in `yidam/design/tokens.css`** rather than from a list in this file. That entry point is
/// what the docs site and the editor import, so the exporter embeds what they load, in the
/// order they load it. Order is load-bearing: `semantic.css` resolves `var(--ink-…)` from
/// the files above it, so a rearrangement produces a stylesheet whose variables silently
/// resolve to nothing.
fn emit_design_tokens() {
    // Through the crate-root symlink (`yidam/cli/design -> ../design`), not `../design`
    // directly. `cargo package` copies only what lives under the crate root, so a build
    // script reading past it produces a tarball whose build fails for everyone installing
    // from crates.io while every CI job here stays green — `packaging.rs` caught exactly
    // that when this was written, and its module header records the two releases that
    // shipped one command away from the same thing.
    let design = std::path::Path::new("design");
    let entry_path = design.join("tokens.css");
    println!("cargo:rerun-if-changed={}", entry_path.display());

    let entry = std::fs::read_to_string(&entry_path)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", entry_path.display()));
    // `@import "./tokens/colors.css";`: the relative imports, in file order. The same parse
    // `design_tokens.rs` uses, so the gate and the build cannot read two different lists.
    let paths: Vec<&str> = entry
        .lines()
        .filter_map(|l| l.trim().strip_prefix("@import \"./"))
        .filter_map(|r| r.split('"').next())
        .collect();
    assert!(
        !paths.is_empty(),
        "{} imports no relative stylesheet",
        entry_path.display()
    );

    let mut bundle = String::from(
        "/* Generated at build time from the imports in yidam/design/tokens.css — do not edit. */\n",
    );
    for rel in paths {
        let path = design.join(rel);
        println!("cargo:rerun-if-changed={}", path.display());
        let css = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "{} is imported by tokens.css and unreadable ({e})",
                path.display()
            )
        });
        let _ = write!(bundle, "\n/* {rel} */\n");
        // Every `@import` is dropped, because a concatenation has no use for one. The
        // relative ones (`styles.css` is nothing else) name files already inlined above, and
        // would resolve against the exported page's `assets/` if a browser honoured them. A
        // remote one is a request to a third party from a page opened over `file://`, made
        // before anything on it is clicked and named in no config: `tokens/fonts.css` was one,
        // asking Google for the four families, until they were vendored (#1680).
        let mut omitted = 0;
        for line in css.lines() {
            if line.trim_start().starts_with("@import") {
                omitted += 1;
            } else {
                bundle.push_str(line);
                bundle.push('\n');
            }
        }
        // Said in the output, because the file's own header may still describe the rule that
        // is no longer under it.
        if omitted > 0 {
            let _ = writeln!(
                bundle,
                "/* {omitted} import rule(s) omitted from this bundle: an exported page \
                 requests nothing. */"
            );
        }
    }

    // A bundle that resolved to nothing would still compile and still export, producing an
    // unstyled page nobody would notice until they opened one.
    assert!(
        bundle.contains("--ink-900") && bundle.contains("--verified-bg"),
        "the design bundle is missing tokens the web agent uses; the imports in \
         tokens.css no longer name the palette"
    );

    // The filter above reads lines, and CSS is not line-oriented: an `@import` that opens
    // mid-line, or a `url()` naming a host, would put the request back with nothing here
    // changing. So the result is checked as rules, comments aside.
    let rules = without_comments(&bundle);
    assert!(
        !rules.contains("@import"),
        "the design bundle still carries an @import, so the exported page would make a \
         request its reader was not asked about (#1680)"
    );
    for (at, _) in rules.match_indices("url(") {
        let target = rules[at + 4..].trim_start_matches([' ', '\'', '"']);
        assert!(
            !["http:", "https:", "//"]
                .iter()
                .any(|scheme| target.starts_with(scheme)),
            "the design bundle names a remote resource, and the exported page is opened \
             offline (#1680): url({}",
            target.chars().take(60).collect::<String>()
        );
    }

    let out = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"))
        .join("design-tokens.css");
    std::fs::write(&out, bundle).expect("writing the design bundle");
}

/// The design system's vendored fonts, as a Rust slice of `(path, bytes)` the binary embeds.
///
/// `tokens/fonts.css` names its files by relative `url()`, and the concatenated bundle is
/// written to `assets/main.css`, so an exported page needs the same tree under `assets/`
/// (#1680). The list is read from the directory rather than kept by hand: forty-four files
/// and four licences, any of which a hand-kept list could miss while the page still renders
/// in a fallback face.
///
/// Every path is built from `CARGO_MANIFEST_DIR` through the crate-root `design` symlink, and
/// asserted to stay there. `packaging.rs` cannot read an `include_bytes!` this script writes,
/// so the rule it enforces on the sources is enforced here instead: a path outside the crate
/// root would be absent from the published tarball.
fn emit_design_fonts() {
    let crate_root =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    // `design/tokens`, the directory `fonts.css`'s relative URLs resolve against.
    let tokens = std::path::Path::new("design").join("tokens");
    let fonts = tokens.join("fonts");
    // A directory: cargo scans everything under it for changes.
    println!("cargo:rerun-if-changed={}", fonts.display());

    let mut files = Vec::new();
    let mut families: Vec<_> = std::fs::read_dir(&fonts)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", fonts.display()))
        .map(|e| e.expect("a font directory entry").path())
        .collect();
    families.sort();
    // A dot-file (`.DS_Store`) is the file manager's, not the design system's.
    let visible = |p: &std::path::PathBuf| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| !n.starts_with('.'))
    };
    families.retain(visible);
    for family in families {
        let mut entries: Vec<_> = std::fs::read_dir(&family)
            .unwrap_or_else(|e| panic!("{} is unreadable ({e})", family.display()))
            .map(|e| e.expect("a font file entry").path())
            .filter(visible)
            .collect();
        entries.sort();
        // Each family ships under the OFL, whose licence must travel with the fonts.
        assert!(
            entries.iter().any(|p| p.ends_with("LICENSE")),
            "{} has no LICENSE beside its fonts",
            family.display()
        );
        files.extend(entries);
    }

    let mut out = String::from("// Generated by build.rs from yidam/design/tokens/fonts/.\n&[\n");
    let (mut woff2, mut licences) = (0, 0);
    for path in &files {
        let rel = path
            .strip_prefix(&tokens)
            .expect("a font file sits under design/tokens/")
            .to_str()
            .expect("font paths are UTF-8")
            .replace('\\', "/");
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.ends_with(".woff2") {
            woff2 += 1;
        } else if name == "LICENSE" {
            licences += 1;
        } else {
            panic!(
                "{} is neither a woff2 file nor a LICENSE; only those are vendored",
                path.display()
            );
        }
        // Joined onto the crate root and never through `..`, so it stays inside it.
        let absolute = crate_root.join(path);
        assert!(
            !rel.contains(".."),
            "{} would be compiled in from outside the crate root, and be absent from the \
             published tarball",
            absolute.display()
        );
        let _ = writeln!(
            out,
            "    ({rel:?}, include_bytes!({:?})),",
            absolute.display().to_string()
        );
    }
    out.push_str("]\n");

    assert!(
        woff2 > 0 && licences > 0,
        "design/tokens/fonts/ holds {woff2} woff2 file(s) and {licences} licence(s); the \
         exported page would name fonts it does not carry"
    );

    let dest = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"))
        .join("design-fonts.rs");
    std::fs::write(&dest, out).expect("writing the font list");
}

/// Every worked corpus under `examples/`, as a table the binary can write out (#2271).
///
/// `yidam init --example <name>` writes one of these into the repository the shell stands
/// in, so a reader who installed the binary reaches a corpus with a passing gate without
/// cloning the template. Read through the crate-root symlink (`yidam/cli/example-corpora ->
/// ../../examples`) for the reason `design/` is: `cargo package` copies only what lives under
/// the crate root.
///
/// **The file list comes from `git ls-files` where there is one**, and that is what the suite
/// materialises an example from too (`tests/common/mod.rs`). A walk would also pick up an
/// index someone built inside an example, or a `.DS_Store`, and ship it. A crates.io tarball
/// has no repository, and there the walk is the only list: cargo has already filtered it to
/// what was tracked when it packaged.
///
/// An example is a directory holding a `.yidam/`. `examples/README.md` describes the
/// directory and is not one.
fn emit_example_corpora() {
    let crate_root =
        std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let dir = std::path::Path::new("example-corpora");
    // A directory: cargo scans everything under it for changes, an added file included.
    println!("cargo:rerun-if-changed={}", dir.display());

    let tracked: Vec<String> = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["ls-files", "-z", "--", "."])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split('\0')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut files: Vec<String> = if tracked.is_empty() {
        walk_files(dir, dir)
    } else {
        tracked
    };
    files.sort();

    let mut examples: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for rel in files {
        let Some((name, inner)) = rel.split_once('/') else {
            continue; // examples/README.md
        };
        if inner.rsplit('/').next() == Some(".DS_Store") {
            continue;
        }
        examples
            .entry(name.to_string())
            .or_default()
            .push(inner.to_string());
    }
    examples.retain(|_, files| files.iter().any(|f| f.starts_with(".yidam/")));
    assert!(
        examples.contains_key("streamflow"),
        "{} holds no `streamflow` example, and the quickstart writes that one; the build \
         is reading the wrong directory",
        dir.display()
    );

    let mut out = String::from("// Generated by build.rs from examples/ — do not edit.\n&[\n");
    for (name, files) in &examples {
        let _ = writeln!(out, "    ({name:?}, &[");
        for rel in files {
            assert!(
                !rel.split('/').any(|p| p == ".."),
                "{name}/{rel} would be compiled in from outside the crate root"
            );
            let absolute = crate_root.join(dir).join(name).join(rel);
            let _ = writeln!(
                out,
                "        ({rel:?}, include_bytes!({:?})),",
                absolute.display().to_string()
            );
        }
        out.push_str("    ]),\n");
    }
    out.push_str("]\n");

    let dest = std::path::Path::new(&std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"))
        .join("example-corpora.rs");
    std::fs::write(&dest, out).expect("writing the example table");
}

/// Every file under `dir`, relative to `base`, with `/` separators. The tarball's list.
fn walk_files(base: &std::path::Path, dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{} is unreadable ({e})", dir.display()));
    for entry in entries {
        let path = entry.expect("an example directory entry").path();
        if path.is_dir() {
            out.extend(walk_files(base, &path));
        } else {
            let rel = path
                .strip_prefix(base)
                .expect("a walked file sits under the walk's root")
                .to_str()
                .expect("example paths are UTF-8")
                .replace('\\', "/");
            out.push(rel);
        }
    }
    out
}

/// Re-run when the checked-out commit changes, in a clone and in a worktree alike.
///
/// Which paths say so is [`head_watch::watched`]'s. None of them may be missing: cargo reads a
/// watched path that is missing as changed, and recompiles the crate on every build.
fn watch_head() {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
    };
    println!("cargo:rerun-if-changed=head_watch.rs");
    for path in head_watch::watched(std::path::Path::new("."), git) {
        println!("cargo:rerun-if-changed={path}");
    }
}

/// Ask Windows for the main-thread stack that Linux and macOS give, 8 MiB.
///
/// Its default is 1 MiB, and a debug build needs most of that only to build the argument parser:
/// measured on 2026-12-30, `yidam init` overflowed 768 KiB and ran in 1 MiB. A patch release of
/// `clap` then took it past the limit (#3247), on Windows alone. The reserve is address space,
/// so what is not used costs nothing.
fn reserve_main_stack() {
    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
}

fn main() {
    emit_design_tokens();
    emit_design_fonts();
    emit_example_corpora();
    reserve_main_stack();

    // Only re-run when HEAD moves, not on every source edit.
    watch_head();
    println!("cargo:rerun-if-env-changed=YIDAM_BUILD_COMMIT");

    let commit = std::env::var("YIDAM_BUILD_COMMIT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=YIDAM_BUILD_COMMIT={commit}");
}
