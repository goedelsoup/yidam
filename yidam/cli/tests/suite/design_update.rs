//! `scripts/design-update.sh` copies a rigpai/design release here whole, or changes nothing (#3295).
//!
//! It runs in a scratch tree with `curl` replaced by a stub first on `PATH`, which answers from a
//! directory and records what it was asked for. The bundle is a small one built here.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common::repo_root;

const RELEASES: &str = "https://github.com/rigpai/design/releases/download";

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("a file has a parent")).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn shell(dir: &Path, script: &str) {
    let ok = Command::new("bash")
        .args(["-euc", script])
        .current_dir(dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "{script}");
}

struct Scratch(tempfile::TempDir);

impl Scratch {
    fn new() -> Self {
        let it = Self(tempfile::tempdir().unwrap());
        let script = std::fs::read_to_string(repo_root().join("scripts/design-update.sh")).unwrap();
        put(&it.repo(), "scripts/design-update.sh", &script);
        std::fs::create_dir_all(it.repo().join("yidam")).unwrap();
        // The stub directory is written into the stub, so that no variable has to carry it.
        let stub = it.0.path().join("stub");
        let curl = format!(
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do case \"$1\" in -o) to=$2; shift ;; \
             https:*) url=$1 ;; esac; shift; done\n\
             echo \"$url\" >> '{0}/asked'\nexec cp '{0}/'\"${{url##*/}}\" \"$to\"\n",
            stub.display()
        );
        put(it.0.path(), "stub/curl", &curl);
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(it.0.path().join("stub/curl"), mode).unwrap();
        it
    }

    fn repo(&self) -> PathBuf {
        self.0.path().join("repo")
    }

    /// Publish a bundle of these files at `version`, with a checksum that matches.
    fn release(&self, version: &str, files: &[(&str, &str)]) {
        let build = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            put(build.path(), &format!("yidam/{rel}"), text);
        }
        let archive = format!("yidam-v{version}.tar.gz");
        shell(
            build.path(),
            &format!(
                "tar -czf {archive} yidam\n\
                 {{ sha256sum {archive} 2>/dev/null || shasum -a 256 {archive}; }} > SHA256SUMS"
            ),
        );
        for file in [archive.as_str(), "SHA256SUMS"] {
            std::fs::copy(
                build.path().join(file),
                self.0.path().join("stub").join(file),
            )
            .unwrap();
        }
    }

    fn update(&self, version: &str) -> (bool, String) {
        let stub = self.0.path().join("stub");
        let path = format!(
            "{}:{}",
            stub.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = Command::new("bash")
            .arg(self.repo().join("scripts/design-update.sh"))
            .arg(version)
            .env("PATH", path)
            .output()
            .unwrap();
        let said = [out.stdout, out.stderr].concat();
        (
            out.status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    }

    /// The paths the lock names, in its order.
    fn locked(&self) -> Vec<String> {
        read(&self.repo(), "yidam/design.lock")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once("  "))
            .map(|(_, path)| path.to_string())
            .collect()
    }
}

const FIRST: &[(&str, &str)] = &[
    ("VERSION", "1.0.0\n"),
    ("design/tokens.css", "one\n"),
    ("design/components/Old.jsx", "old\n"),
    ("icons/docs/favicon.svg", "favicon one\n"),
    ("icons/docs/logo-mark.svg", "mark\n"),
    ("icons/vscode/old.svg", "old\n"),
];

#[test]
fn an_update_replaces_the_copy_whole_and_locks_it() {
    let s = Scratch::new();
    let repo = s.repo();
    // What was here before the first update, and a file beside the icons that is not one.
    put(&repo, "yidam/design/hand-made.css", "gone\n");
    put(&repo, "yidam/web/docs/public/robots.txt", "stays\n");

    s.release("1.0.0", FIRST);
    let (ok, said) = s.update("1.0.0");
    assert!(ok, "{said}");
    let asked = read(s.0.path(), "stub/asked");
    assert_eq!(
        asked.lines().collect::<Vec<_>>(),
        [
            format!("{RELEASES}/v1.0.0/yidam-v1.0.0.tar.gz"),
            format!("{RELEASES}/v1.0.0/SHA256SUMS"),
        ]
    );
    assert!(!repo.join("yidam/design/hand-made.css").exists());
    assert_eq!(
        s.locked(),
        [
            "yidam/design/components/Old.jsx",
            "yidam/design/tokens.css",
            "yidam/editors/vscode/resources/old.svg",
            "yidam/web/docs/public/favicon.svg",
            "yidam/web/docs/src/assets/logo-mark.svg",
        ]
    );

    // The second release drops a component and an icon, and is asked for with its `v`.
    s.release(
        "1.1.0",
        &[
            ("design/tokens.css", "two\n"),
            ("icons/docs/favicon.svg", "favicon two\n"),
        ],
    );
    let (ok, said) = s.update("v1.1.0");
    assert!(ok, "{said}");
    assert_eq!(read(&repo, "yidam/design/tokens.css"), "two\n");
    assert_eq!(
        read(&repo, "yidam/web/docs/public/favicon.svg"),
        "favicon two\n"
    );
    for dropped in [
        "yidam/design/components",
        "yidam/editors/vscode/resources/old.svg",
        "yidam/web/docs/src/assets/logo-mark.svg",
    ] {
        assert!(!repo.join(dropped).exists(), "{dropped} is still here");
    }
    assert_eq!(
        read(&repo, "yidam/web/docs/public/robots.txt"),
        "stays\n",
        "a file the update did not place"
    );
    assert_eq!(
        s.locked(),
        [
            "yidam/design/tokens.css",
            "yidam/web/docs/public/favicon.svg"
        ]
    );
    assert!(read(&repo, "yidam/design.lock").contains("\nversion 1.1.0\n"));
}

/// Each of these is refused before anything in the repository moves.
#[test]
fn a_bundle_it_cannot_vouch_for_changes_nothing() {
    let css = ("design/tokens.css", "new\n");
    let icon = ("icons/docs/favicon.svg", "new\n");
    type Files<'a> = &'a [(&'a str, &'a str)];
    let cases: [(Files, &str, &str); 5] = [
        (
            &[css, icon],
            "echo cut >> yidam-v2.0.0.tar.gz",
            "the release says",
        ),
        (
            &[css, icon],
            ": > SHA256SUMS",
            "is not in the release's SHA256SUMS",
        ),
        (&[icon], "", "has no design/tokens.css"),
        (&[css], "", "has no icons"),
        (
            &[css, icon, ("icons/app/icon.png", "new\n")],
            "",
            "does not know where it goes",
        ),
    ];
    for (files, tamper, why) in cases {
        let s = Scratch::new();
        s.release("1.0.0", FIRST);
        let (ok, said) = s.update("1.0.0");
        assert!(ok, "{said}");
        let lock = read(&s.repo(), "yidam/design.lock");

        s.release("2.0.0", files);
        shell(&s.0.path().join("stub"), tamper);
        let (ok, said) = s.update("2.0.0");
        assert!(!ok, "{why}: {said}");
        assert!(said.contains(why), "wanted `{why}`: {said}");
        assert_eq!(read(&s.repo(), "yidam/design.lock"), lock, "{why}");
        for path in s.locked() {
            assert_ne!(read(&s.repo(), &path), "new\n", "{why}: {path}");
        }
    }
}

#[test]
fn a_version_is_a_version() {
    let s = Scratch::new();
    let (ok, said) = s.update("../main");
    assert!(!ok);
    assert!(said.contains("is not a version"), "{said}");
}
