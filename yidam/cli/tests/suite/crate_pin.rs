//! `scripts/crate-pin.sh` says when an exact pin is behind crates.io (#2700).
//!
//! `.github/workflows/crate-pins.yml` runs it weekly over the live index. Here the index is a
//! few lines on stdin and the manifest is a scratch one, so each answer is made to happen.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::common::repo_root;

/// Run the script beside a manifest that says `dependency`, over `(version, yanked)` lines.
fn compare(dependency: &str, index: &[(&str, bool)]) -> (Option<i32>, String) {
    let tmp = tempfile::tempdir().unwrap();
    let put = |rel: &str, text: &str| {
        let path = tmp.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(""))).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let script = std::fs::read_to_string(repo_root().join("scripts/crate-pin.sh")).unwrap();
    put("scripts/crate-pin.sh", &script);
    put("yidam/cli/Cargo.toml", dependency);

    let mut child = Command::new("bash")
        .arg(tmp.path().join("scripts/crate-pin.sh"))
        .arg("ml-kem")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for (vers, yanked) in index {
        // The script may refuse the manifest before it reads a line.
        let _ = writeln!(
            stdin,
            r#"{{"name":"ml-kem","vers":"{vers}","yanked":{yanked}}}"#
        );
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

const PINNED: &str = "ml-kem = { version = \"=0.3.8\", default-features = false }\n";

#[test]
fn a_newer_release_fails_and_names_both_versions() {
    let (code, said) = compare(
        PINNED,
        &[("0.3.8", false), ("0.3.10", false), ("0.3.9", false)],
    );
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("pins ml-kem 0.3.8 and crates.io has 0.3.10"),
        "{said}"
    );
}

#[test]
fn a_yanked_pin_fails() {
    let (code, said) = compare(PINNED, &[("0.3.7", false), ("0.3.8", true)]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("was yanked"), "{said}");
}

#[test]
fn the_newest_release_passes_over_a_pre_release_and_a_yanked_one() {
    let index = [("0.3.8", false), ("0.4.0-rc.1", false), ("0.3.9", true)];
    let (code, said) = compare(PINNED, &index);
    assert_eq!(code, Some(0), "{said}");
}

/// Neither is an answer about the pin, so neither passes.
#[test]
fn a_range_or_another_crates_index_is_an_error() {
    let (code, said) = compare("ml-kem = \"0.3\"\n", &[("0.3.8", false)]);
    assert_eq!(code, Some(2), "{said}");
    for index in [&[][..], &[("9.0.0", false)]] {
        let (code, said) = compare(PINNED, index);
        assert_eq!(code, Some(2), "{said}");
    }
}
