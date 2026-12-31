use std::path::Path;

use anyhow::Result;

use super::regen::say;
use crate::corpus::views::render_skills_index;
use crate::ignored::Ignored;
use crate::parse::parse_frontmatter;
use crate::paths::yidam_skills_dir;
use crate::regen::update_file_regen;
use crate::walk::walk_md_files;

/// `yidam agents-index`, or with `left_out` the generator of its block: see [`say`].
pub(super) fn agents_index(root: Option<&Path>, left_out: Option<&Ignored>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let agents_dir = root.join("agents");
    let content = say(&root, left_out, |out| Ok(render_agents(&agents_dir, out)))?;
    update_file_regen(
        &agents_dir.join("README.md"),
        "yidam agents-index",
        &content,
    )
}

fn render_agents(agents_dir: &Path, left_out: &Ignored) -> String {
    let agents = left_out.keep(walk_md_files(agents_dir));
    if agents.is_empty() {
        "_No domain-specific agents yet._".to_string()
    } else {
        let mut rows = vec![
            "| Agent | Description |".to_string(),
            "|---|---|".to_string(),
        ];
        for path in &agents {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            let fm = parse_frontmatter(&text);
            let name = fm.name.unwrap_or_else(|| {
                path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string()
            });
            let desc = fm.description.unwrap_or_else(|| "—".to_string());
            let filename = path.file_name().unwrap_or_default().to_string_lossy();
            rows.push(format!("| [{name}]({filename}) | {desc} |"));
        }
        rows.join("\n")
    }
}

/// `yidam skills-index`, or with `left_out` the generator of its block: see [`say`].
pub(super) fn skills_index(root: Option<&Path>, left_out: Option<&Ignored>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let skills_dir = yidam_skills_dir(&root);
    let content = say(&root, left_out, |out| {
        Ok(render_skills_index(&skills_dir, out))
    })?;
    update_file_regen(
        &skills_dir.join("README.md"),
        "yidam skills-index",
        &content,
    )
}

/// `yidam agents-index`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct AgentsIndexArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
}

impl AgentsIndexArgs {
    /// Run `yidam agents-index` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| agents_index(self.root.as_deref(), None))
    }
}

/// `yidam skills-index`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct SkillsIndexArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
}

impl SkillsIndexArgs {
    /// Run `yidam skills-index` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| skills_index(self.root.as_deref(), None))
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{AgentsIndexArgs, SkillsIndexArgs};

    #[derive(Parser)]
    struct AgentsIndexArgsHarness {
        #[command(flatten)]
        args: AgentsIndexArgs,
    }

    fn agents_index_args(argv: &[&str]) -> Result<AgentsIndexArgs, clap::Error> {
        AgentsIndexArgsHarness::try_parse_from(
            std::iter::once("agents-index").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn agents_index_bare_reads_here() {
        let a = agents_index_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
    }

    #[test]
    fn agents_index_root_lands_in_its_field() {
        let a = agents_index_args(&["--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
    }

    #[test]
    fn agents_index_refuses_a_format_it_does_not_take() {
        let e = agents_index_args(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[derive(Parser)]
    struct SkillsIndexArgsHarness {
        #[command(flatten)]
        args: SkillsIndexArgs,
    }

    fn skills_index_args(argv: &[&str]) -> Result<SkillsIndexArgs, clap::Error> {
        SkillsIndexArgsHarness::try_parse_from(
            std::iter::once("skills-index").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn skills_index_bare_reads_here() {
        let a = skills_index_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
    }

    #[test]
    fn skills_index_root_lands_in_its_field() {
        let a = skills_index_args(&["--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
    }

    #[test]
    fn skills_index_refuses_a_format_it_does_not_take() {
        let e = skills_index_args(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
