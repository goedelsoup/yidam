//! The plugin's skills, served beside the corpus's own (#2229).
//!
//! `yidam/plugin/skills/` is the single source of the skills that say when to reach for
//! each tool. Only Claude Code read them. This module compiles those same files into the
//! binary, so a client with no plugin is offered them as prompts and resources too.
//!
//! # Why this is not the second copy `prompts.rs` once refused
//!
//! The objection was that a derived repository has no `yidam/` directory, and that bytes
//! compiled into the binary would be "a second copy of the plugin". A copy someone maintains
//! can drift. These bytes are `include_str!` of the plugin's own files, through the
//! `plugin-skills` symlink in the crate (the way `mcp-contract.json` reaches the parity
//! directory, so `cargo package` carries them), so there is no second file to edit. The
//! binary and the plugin are built from one tree, and [`tests::every_skill_the_plugin_ships_is_served`]
//! fails when a skill is added to one and not the other.
//!
//! The corpus wins a name clash: a corpus that authors its own `running-a-round` is served
//! its own, and the plugin's is not offered under that name.
//!
//! `starting-a-corpus` is not served. It is for a project that is not a corpus, where the
//! server refuses to start and so serves nothing.

/// (name, text) of every plugin skill a running server offers.
pub(crate) const SKILLS: &[(&str, &str)] = &[
    (
        "answering-from-a-corpus",
        include_str!("../../../plugin-skills/answering-from-a-corpus/SKILL.md"),
    ),
    (
        "citing-a-dependency",
        include_str!("../../../plugin-skills/citing-a-dependency/SKILL.md"),
    ),
    (
        "linking-a-node",
        include_str!("../../../plugin-skills/linking-a-node/SKILL.md"),
    ),
    (
        "reading-a-corpus",
        include_str!("../../../plugin-skills/reading-a-corpus/SKILL.md"),
    ),
    (
        "resolving-in-a-sangha",
        include_str!("../../../plugin-skills/resolving-in-a-sangha/SKILL.md"),
    ),
    (
        "revising-a-class",
        include_str!("../../../plugin-skills/revising-a-class/SKILL.md"),
    ),
    (
        "running-a-round",
        include_str!("../../../plugin-skills/running-a-round/SKILL.md"),
    ),
    (
        "starting-a-session",
        include_str!("../../../plugin-skills/starting-a-session/SKILL.md"),
    ),
    (
        "storing-an-artifact",
        include_str!("../../../plugin-skills/storing-an-artifact/SKILL.md"),
    ),
    (
        "tagging-a-claim",
        include_str!("../../../plugin-skills/tagging-a-claim/SKILL.md"),
    ),
    (
        "upgrading-a-corpus",
        include_str!("../../../plugin-skills/upgrading-a-corpus/SKILL.md"),
    ),
    (
        "writing-a-corpus-commit",
        include_str!("../../../plugin-skills/writing-a-corpus-commit/SKILL.md"),
    ),
];

/// The skill the server leaves out, and why: see the module header.
#[cfg(test)]
pub(crate) const NOT_SERVED: &[&str] = &["starting-a-corpus"];

#[cfg(test)]
mod tests {
    use super::*;

    fn on_disk() -> Vec<String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin-skills");
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("the plugin's skills directory is readable")
            .filter_map(Result::ok)
            .filter(|e| e.path().join("SKILL.md").is_file())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn every_skill_the_plugin_ships_is_served() {
        let mut served: Vec<String> = SKILLS
            .iter()
            .map(|(n, _)| (*n).to_string())
            .chain(NOT_SERVED.iter().map(|n| (*n).to_string()))
            .collect();
        served.sort();
        assert_eq!(
            served,
            on_disk(),
            "a skill in yidam/plugin/skills/ is neither in SKILLS nor named in NOT_SERVED"
        );
    }

    #[test]
    fn what_is_served_is_the_file_and_names_itself() {
        for (name, text) in SKILLS {
            let header = crate::parse::parse_frontmatter(text);
            assert_eq!(header.name.as_deref(), Some(*name), "{name}");
            assert!(header.description.is_some(), "{name} states no description");
        }
    }

    /// Only a skill declared for the no-corpus state may be left out.
    #[test]
    fn the_skills_left_out_are_the_ones_for_no_corpus() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin-skills");
        for name in on_disk() {
            let toml = std::fs::read_to_string(dir.join(&name).join("skill.toml")).unwrap();
            let for_no_corpus = toml.lines().any(|l| l.trim() == "state = \"no-corpus\"");
            assert_eq!(for_no_corpus, NOT_SERVED.contains(&name.as_str()), "{name}");
        }
    }
}
