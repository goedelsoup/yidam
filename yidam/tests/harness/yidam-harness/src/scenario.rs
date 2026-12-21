use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// A typo in a key is refused rather than ignored: `seed_concept:` for `seed_concepts:` would
/// otherwise read as a missing field at best, and an optional key spelled wrong would read as
/// nothing at all.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    pub domain: String,
    pub central_question: String,
    pub seed_concepts: Vec<SeedConcept>,
    pub good_bootstrap_looks_like: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeedConcept {
    pub name: String,
    pub hint: String,
}

/// The one file in the scenarios directory that is not a scenario.
const README: &str = "README.md";

pub fn load(path: &Path) -> Result<Scenario> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("reading scenario: {}", path.display()))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .with_context(|| format!("scenario path has no file stem: {}", path.display()))?;
    parse(&content, stem).with_context(|| format!("loading scenario: {}", path.display()))
}

/// Everything `load` checks, on text already read. `stem` is the file name without its
/// extension: results are filed under the `id`, so a file renamed without its `id` would
/// write its results beside another scenario's history.
pub fn parse(content: &str, stem: &str) -> Result<Scenario> {
    // Scenario files are markdown with YAML frontmatter delimited by `---`
    let yaml =
        extract_frontmatter(content).with_context(|| "scenario file has no YAML frontmatter")?;
    let scenario: Scenario =
        yidam_core::yaml::from_str(yaml).with_context(|| "parsing scenario frontmatter")?;

    if scenario.id != stem {
        bail!(
            "id `{}` does not match the file name `{stem}.md`",
            scenario.id
        );
    }
    if scenario.seed_concepts.is_empty() {
        bail!("seed_concepts is empty: the domain owner needs at least one concept to answer from");
    }
    Ok(scenario)
}

/// Load every scenario in `dir`, keeping each file's own verdict so a caller can report all
/// the failures at once instead of the first.
pub fn load_dir(dir: &Path) -> Result<Vec<(PathBuf, Result<Scenario>)>> {
    let mut paths = Vec::new();
    let entries = std::fs::read_dir(dir)
        .with_context(|| format!("reading scenario directory: {}", dir.display()))?;
    for entry in entries {
        let path = entry
            .with_context(|| format!("reading scenario directory: {}", dir.display()))?
            .path();
        let is_scenario = path.extension().is_some_and(|e| e == "md")
            && path.file_name().is_some_and(|n| n != README);
        if is_scenario && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths
        .into_iter()
        .map(|path| {
            let loaded = load(&path);
            (path, loaded)
        })
        .collect())
}

fn extract_frontmatter(content: &str) -> Option<&str> {
    let body = content.trim_start();
    let body = body.strip_prefix("---\n")?;
    let end = body.find("\n---")?;
    Some(&body[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "---\nid: test\ndomain: d\ncentral_question: q\nseed_concepts:\n  - name: c\n    hint: h\ngood_bootstrap_looks_like: g\n---\n# body\n";

    /// The whole error chain, which is what a person reading the failure sees.
    fn refusal(content: &str, stem: &str) -> String {
        format!("{:#}", parse(content, stem).unwrap_err())
    }

    #[test]
    fn parses_frontmatter() {
        let s = parse(VALID, "test").unwrap();
        assert_eq!(s.id, "test");
        assert_eq!(s.seed_concepts.len(), 1);
    }

    #[test]
    fn refuses_a_file_with_no_frontmatter() {
        assert!(refusal("# Scenarios\n", "test").contains("no YAML frontmatter"));
    }

    #[test]
    fn refuses_a_missing_required_field() {
        let content = VALID.replace("central_question: q\n", "");
        assert!(refusal(&content, "test").contains("missing field `central_question`"));
    }

    #[test]
    fn refuses_an_id_that_is_not_the_file_stem() {
        let message = refusal(VALID, "renamed");
        assert!(message.contains("id `test`"), "{message}");
        assert!(message.contains("`renamed.md`"), "{message}");
    }

    #[test]
    fn refuses_an_empty_seed_list() {
        let content = VALID.replace(
            "seed_concepts:\n  - name: c\n    hint: h\n",
            "seed_concepts: []\n",
        );
        assert!(refusal(&content, "test").contains("seed_concepts is empty"));
    }

    #[test]
    fn refuses_an_unknown_key() {
        let content = VALID.replace("domain: d\n", "domain: d\ncentral_qestion: typo\n");
        assert!(refusal(&content, "test").contains("unknown field `central_qestion`"));
    }

    /// Neither key was ever read. A scenario that sets one is told so, rather than run as
    /// though the key had taken effect.
    #[test]
    fn refuses_the_optional_keys_the_schema_once_described() {
        for key in ["min_harness: 0.4.0", "tags: [a]"] {
            let content = VALID.replace("domain: d\n", &format!("domain: d\n{key}\n"));
            assert!(
                refusal(&content, "test").contains("unknown field"),
                "{key} was accepted"
            );
        }
    }

    #[test]
    fn refuses_an_unknown_key_on_a_seed_concept() {
        let content = VALID.replace("    hint: h\n", "    hint: h\n    note: n\n");
        assert!(refusal(&content, "test").contains("unknown field `note`"));
    }

    #[test]
    fn load_dir_skips_the_readme_and_reports_each_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("test.md"), VALID).unwrap();
        std::fs::write(dir.path().join("other.md"), VALID).unwrap();
        std::fs::write(dir.path().join("README.md"), "# Scenarios\n").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "not a scenario\n").unwrap();

        let loaded = load_dir(dir.path()).unwrap();
        let verdicts: Vec<(String, bool)> = loaded
            .iter()
            .map(|(path, result)| {
                (
                    path.file_name().unwrap().to_string_lossy().into_owned(),
                    result.is_ok(),
                )
            })
            .collect();
        assert_eq!(
            verdicts,
            vec![
                ("other.md".to_string(), false),
                ("test.md".to_string(), true)
            ]
        );
    }
}
