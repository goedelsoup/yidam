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
                let clean = || {
                    let mut cmd = Command::new("codex");
                    cmd.env_clear()
                        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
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
                check_sandbox(clean(), worktree, home.path())?;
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
                    version,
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
    std::fs::write(home.join("config.toml"), include_str!("codex.toml"))?;
    Ok(())
}

#[cfg(not(unix))]
fn prepare_home(_: &Path) -> Result<()> {
    bail!("isolated Codex sign-in currently requires Unix")
}

/// Probe both names without reading any bytes. Fail closed if the sandbox is unavailable.
fn check_sandbox(mut command: Command, worktree: &Path, home: &Path) -> Result<()> {
    let link = home.join("auth.json");
    let output = command
        .current_dir(worktree)
        .args([
            "sandbox",
            "-P",
            "bootstrap",
            "/bin/sh",
            "-c",
            r#"for file do
                if (exec 3< "$file") 2>/dev/null; then exit 1; fi
            done
            echo blocked"#,
            "probe",
        ])
        .arg(&link)
        .arg(link.canonicalize()?)
        .output()
        .context("checking Codex sandbox")?;
    if !output.status.success() || output.stdout != b"blocked\n" {
        bail!("Codex sandbox could not verify sign-in isolation");
    }
    Ok(())
}
