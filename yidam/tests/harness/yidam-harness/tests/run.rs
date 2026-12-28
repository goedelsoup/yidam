//! `harness run` end to end, against a stub `claude`.
//!
//! No test ran the command until #2841, and no scenario had been able to run for four months.
//! The stub stands in for the model: it records that it was called and writes one corpus file.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A directory holding an executable `claude`, and the file it appends to when called.
struct Stub {
    dir: tempfile::TempDir,
}

impl Stub {
    fn new() -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let claude = dir.path().join("claude");
        std::fs::write(
            &claude,
            "#!/bin/sh\n\
             cat > /dev/null\n\
             echo called >> \"$STUB_CALLS\"\n\
             mkdir -p .yidam/corpus\n\
             echo 'id: first' > .yidam/corpus/first.yml\n\
             echo '{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        Stub { dir }
    }

    fn calls(&self) -> usize {
        std::fs::read_to_string(self.dir.path().join("calls"))
            .map(|text| text.lines().count())
            .unwrap_or(0)
    }

    fn run(&self, output: &Path) -> Output {
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut path = vec![self.dir.path().to_owned()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        Command::new(env!("CARGO_BIN_EXE_harness"))
            .current_dir(&here)
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("STUB_CALLS", self.dir.path().join("calls"))
            .args(["run", "--scenario"])
            .arg(here.join("../../scenarios/causal-inference.md"))
            .arg("--output")
            .arg(output)
            .output()
            .unwrap()
    }
}

#[test]
fn a_run_on_this_checkout_reaches_the_agent_and_captures_what_it_wrote() {
    let stub = Stub::new();
    let results = tempfile::TempDir::new().unwrap();
    let output = results.path().join("out");

    let run = stub.run(&output);

    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(stub.calls(), 1);
    assert!(output.join(".yidam/corpus/first.yml").is_file());
    assert!(output.join("structural.json").is_file());
}
