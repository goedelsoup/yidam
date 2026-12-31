use crate::{
    find_template_root,
    transcript::{self, RunRecord},
    TRANSCRIPT,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Runner {
    #[default]
    Claude,
    Codex,
}

impl Runner {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub(crate) fn invoke(
        self,
        worktree: &Path,
        prompt: &str,
        model: &str,
        output: &Path,
    ) -> Result<RunRecord> {
        // Claude bypasses permissions. Both agents must only run in the disposable copy.
        if worktree.starts_with(find_template_root()?) {
            bail!("refusing to run the bootstrap agent inside the template");
        }
        let path = output.join(TRANSCRIPT);
        match self {
            Self::Claude => {
                let mut command = Command::new("claude");
                // Default permissions silently deny Write even on a successful exit.
                command.args([
                    "--print",
                    "--model",
                    model,
                    "--verbose",
                    "--output-format",
                    "stream-json",
                    "--permission-mode",
                    "bypassPermissions",
                ]);
                execute(command, worktree, prompt, &path)?;
                transcript::read(&path, model)
            }
            Self::Codex => {
                let home = tempfile::tempdir()?;
                let scratch = tempfile::tempdir()?;
                let scratch_path = scratch.path().canonicalize()?;
                let clean = || {
                    let mut cmd = Command::new("codex");
                    cmd.env_clear()
                        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                        .env("TMPDIR", &scratch_path)
                        .env("HOME", home.path())
                        .env("CODEX_HOME", home.path())
                        .current_dir(home.path());
                    cmd
                };
                let info = clean()
                    .arg("--version")
                    .output()
                    .context("running codex --version — is it installed and in PATH?")?;
                if !info.status.success() {
                    bail!("codex --version failed");
                }
                let version = String::from_utf8(info.stdout)?.trim().to_owned();
                if version.is_empty() {
                    bail!("codex --version returned no version");
                }
                prepare_home(home.path())?;
                write_profile(home.path(), &scratch_path)?;
                check_sandbox(clean(), worktree, home.path(), output)?;
                let mut command = clean();
                command.args([
                    "exec",
                    "--json",
                    "--ephemeral",
                    "--no-read-memories",
                    "--no-subagents",
                    "--web-search",
                    "disabled",
                    "--disable",
                    "apps",
                    "--disable",
                    "plugins",
                    "--model",
                    model,
                    "-",
                ]);
                execute(command, worktree, prompt, &path)?;
                Ok(transcript::codex(
                    &std::fs::read_to_string(path)?,
                    model,
                    Some(version),
                ))
            }
        }
    }
}

fn execute(mut command: Command, worktree: &Path, prompt: &str, path: &Path) -> Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .current_dir(worktree)
        .stdin(Stdio::piped())
        .stdout(std::fs::File::create(path)?)
        .spawn()
        .with_context(|| format!("running {} — is it installed and in PATH?", name))?;
    let sent = child
        .stdin
        .take()
        .context("agent stdin")?
        .write_all(prompt.as_bytes());
    let status = child.wait().context("waiting for the bootstrap agent")?;
    if !status.success() {
        eprintln!(
            "warning: bootstrap agent exited with {status}, see {}",
            path.display()
        );
    }
    if let Err(error) = sent {
        if error.kind() != std::io::ErrorKind::BrokenPipe {
            return Err(error.into());
        }
    }
    Ok(())
}

#[cfg(unix)]
fn prepare_home(home: &Path) -> Result<()> {
    let source = std::env::var_os("CODEX_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".codex")))
        .context("no CODEX_HOME or HOME")?;
    let auth = source
        .join("auth.json")
        .canonicalize()
        .context("Codex requires file sign-in (auth.json)")?;
    // Leave the credential where it is. Neither home is a shell-readable root.
    std::os::unix::fs::symlink(auth, home.join("auth.json"))?;

    Ok(())
}

#[cfg(not(unix))]
fn prepare_home(_: &Path) -> Result<()> {
    bail!("isolated Codex sign-in currently requires Unix")
}

fn write_profile(home: &Path, scratch: &Path) -> Result<()> {
    // Quote paths as TOML basic strings, including the absolute filesystem rule.
    let config = include_str!("codex.toml")
        .replace(
            r#""@PREFIX@""#,
            &serde_json::to_string(&scratch.join("zsh"))?,
        )
        .replace(
            r#""@STATE@""#,
            &serde_json::to_string(&scratch.join("state"))?,
        )
        .replace(
            r#""@CACHE@""#,
            &serde_json::to_string(&scratch.join("cache"))?,
        )
        .replace(r#""@SCRATCH@""#, &serde_json::to_string(scratch)?);
    std::fs::write(home.join("config.toml"), config)?;
    Ok(())
}

/// Probe both sign-in names without reading any bytes. Use empty, harness-owned
/// files for the shared temp and result checks so no existing file is touched.
fn check_sandbox(mut command: Command, worktree: &Path, home: &Path, result: &Path) -> Result<()> {
    let link = home.join("auth.json");
    let shared = tempfile::NamedTempFile::new_in("/tmp")?;
    let capture = tempfile::NamedTempFile::new_in(result)?;
    let shell = if cfg!(target_os = "macos") {
        "/bin/zsh"
    } else {
        "/bin/sh"
    };
    let output = command
        .current_dir(worktree)
        .args([
            "sandbox",
            "-P",
            "bootstrap",
            shell,
            "-lc",
            include_str!("probe.sh"),
            "probe",
        ])
        .arg(&link)
        .arg(link.canonicalize()?)
        .arg(shared.path())
        .arg(capture.path().canonicalize()?)
        .output()
        .context("checking Codex sandbox")?;
    if !output.status.success() || output.stdout != b"blocked\n" {
        let reason = match output.status.code() {
            Some(11) => "shared /tmp or result isolation",
            Some(12) => "private temporary files",
            Some(13) => "git --version",
            Some(14) => "mise --version",
            Some(15) => "yidam --version",
            _ => "sign-in isolation",
        };
        bail!("Codex sandbox could not verify {reason}");
    }
    Ok(())
}

/// Opt-in because a nested sandbox cannot install a second macOS sandbox.
/// This runs local tools with an empty login fixture and never invokes exec.
#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "requires local codex, mise, yidam and macOS sandbox access"]
fn real_profile_isolates_files_and_allows_commits() -> Result<()> {
    let root = tempfile::tempdir()?;
    let dir = |name: &str| -> Result<_> {
        let path = root.path().join(name);
        std::fs::create_dir(&path)?;
        Ok(path.canonicalize()?)
    };
    let worktree = dir("work")?;
    let home = dir("home")?;
    let scratch = dir("scratch")?;
    let result = dir("result")?;
    let empty = root.path().join("empty");
    std::fs::write(&empty, "")?;
    std::os::unix::fs::symlink(empty, home.join("auth.json"))?;
    write_profile(&home, &scratch)?;
    let clean = || {
        let mut cmd = Command::new("codex");
        cmd.current_dir(&worktree)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &home)
            .env("CODEX_HOME", &home)
            .env("TMPDIR", &scratch);
        cmd
    };
    assert!(Command::new("git")
        .current_dir(&worktree)
        .args(["init", "-q"])
        .status()?
        .success());
    check_sandbox(clean(), &worktree, &home, &result)?;
    assert!(clean().args(["sandbox","-P","bootstrap","/bin/sh","-ec",
        "touch probe && git add probe && git -c user.name=harness -c user.email=harness@yidam commit -qm probe"]).status()?.success());
    Ok(())
}
