use super::*;

use serde::de::DeserializeOwned;

/// Do `.yidam/config.toml` and `.yidam/tonpa.toml` parse, and does every key in them mean
/// something (#2243)?
///
/// A config file that does not parse used to surface only through whichever command loaded
/// it first, and `vault` read past one with `unwrap_or_default`. A key in a table that
/// accepts unknown keys was dropped without a word, so `[due] questons_after` left the
/// feature off and nothing said why.
///
/// A parse error is a `fail`: every command that reads the file fails the same way. An
/// unknown key is a `warn` for now. #2246 makes those tables refuse unknown keys one release
/// after this check ships, and this check is the release in between.
pub(super) fn check_config(root: &Path) -> Answer {
    let mut unknown: Vec<String> = vec![];

    let config_path = root.join(".yidam").join("config.toml");
    match std::fs::read_to_string(&config_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Answer::fail(format!("reading .yidam/config.toml: {e}"), None),
        Ok(text) => match ignored::<crate::config::YidamConfig>(&text, CONFIG_TABLES) {
            Err(e) => {
                return Answer::fail(
                    format!(".yidam/config.toml {}", crate::deps::toml_error(&text, &e)),
                    Some("Fix the line named, then run `yidam doctor --only config` again."),
                )
            }
            Ok(keys) => unknown.extend(keys.iter().map(|k| k.describe(".yidam/config.toml"))),
        },
    }

    // Parsed through the loader every other reader uses, so a refused dependency name fails
    // here as it fails there; then once more for the keys that loader drops.
    let tonpa_path = crate::paths::tonpa_config_path(root);
    if let Err(e) = crate::deps::load_config(&tonpa_path) {
        return Answer::fail(
            first_line(&format!("{e:#}")),
            Some("Fix the line named in .yidam/tonpa.toml."),
        );
    }
    if let Ok(text) = std::fs::read_to_string(&tonpa_path) {
        if let Ok(keys) = ignored::<crate::deps::TonpaConfig>(&text, TONPA_TABLES) {
            unknown.extend(keys.iter().map(|k| k.describe(".yidam/tonpa.toml")));
        }
    }

    if unknown.is_empty() {
        return Answer::ok("every key is one this binary reads");
    }
    Answer::warn(
        format!("{} unknown key(s): {}", unknown.len(), unknown.join("; ")),
        Some(
            "Fix the spelling or remove the key. It is read as absent today, and a later \
             release refuses it.",
        ),
    )
}

/// The tables in `config.toml` that still accept a key they do not know, by path, each with
/// the keys it does know. `*` is any one key of a map.
///
/// **Only the lenient ones.** A strict table refuses an unknown key at parse time, and serde's
/// own message already names the keys it expected, so the parse-error arm carries the hint.
/// This list goes when #2246 makes these tables strict too. A test below fails when a table
/// that drops keys is missing here, so a new one cannot quietly lose its suggestion.
const CONFIG_TABLES: &[Table] = &[
    ("", fields_of::<crate::config::YidamConfig>),
    ("index", fields_of::<crate::config::IndexConfig>),
    ("lint", fields_of::<crate::config::LintConfig>),
    ("propose", fields_of::<crate::config::ProposeConfig>),
    ("catalog", fields_of::<crate::config::CatalogConfig>),
    ("doctor", fields_of::<crate::config::DoctorConfig>),
    ("schema", fields_of::<crate::config::SchemaConfig>),
    ("due", fields_of::<crate::config::DueConfig>),
    ("object", fields_of::<crate::config::ObjectConfig>),
    ("serve", fields_of::<crate::config::ServeConfig>),
];

/// [`CONFIG_TABLES`] for `tonpa.toml`.
const TONPA_TABLES: &[Table] = &[
    ("", fields_of::<crate::deps::TonpaConfig>),
    ("package", fields_of::<crate::deps::PackageMeta>),
    ("dependencies.*", fields_of::<crate::deps::Dependency>),
    ("index", fields_of::<crate::deps::IndexConfig>),
];

/// A table's path and the keys it knows.
type Table = (&'static str, fn() -> &'static [&'static str]);

/// One key a lenient table dropped.
#[derive(Debug, PartialEq, Eq)]
struct Unknown {
    /// The tables above it, outermost first. Empty for a top-level key.
    table: Vec<String>,
    key: String,
    line: Option<usize>,
    near: Option<&'static str>,
}

impl Unknown {
    fn describe(&self, file: &str) -> String {
        let mut s = match self.table.is_empty() {
            true => format!("`{}`", self.key),
            false => format!("`[{}] {}`", self.table.join("."), self.key),
        };
        match self.line {
            Some(line) => {
                let _ = write!(s, " ({file} line {line})");
            }
            None => {
                let _ = write!(s, " ({file})");
            }
        }
        if let Some(near) = self.near {
            let _ = write!(s, " — did you mean `{near}`?");
        }
        s
    }
}

/// Deserialize `text` as `T`, returning the keys it dropped, each placed in the file and
/// with its nearest known spelling where `tables` knows the table it sits in.
fn ignored<T: DeserializeOwned>(
    text: &str,
    tables: &[Table],
) -> Result<Vec<Unknown>, toml::de::Error> {
    let mut paths: Vec<Vec<String>> = vec![];
    let de = toml::Deserializer::parse(text)?;
    let _: T = serde_ignored::deserialize(de, |path| paths.push(segments(&path)))?;
    let spanned = toml::de::DeTable::parse(text).ok();
    let mut unknown: Vec<Unknown> = paths
        .into_iter()
        .filter_map(|mut table| {
            let key = table.pop()?;
            let near = tables
                .iter()
                .find(|(pattern, _)| matches(pattern, &table))
                .and_then(|(_, known)| {
                    crate::cmd::query::check::near_miss(&key, known().iter().copied())
                });
            let line = spanned
                .as_ref()
                .and_then(|t| line_of(text, t.get_ref(), &table, &key));
            Some(Unknown {
                table,
                key,
                line,
                near,
            })
        })
        .collect();
    // In the order a reader meets them in the file, not the order serde visits them.
    unknown.sort_by_key(|u| u.line.unwrap_or(usize::MAX));
    Ok(unknown)
}

/// A `serde_ignored` path as the keys and indexes that lead to it.
fn segments(path: &serde_ignored::Path) -> Vec<String> {
    use serde_ignored::Path;
    let mut out = match path {
        Path::Root => return vec![],
        Path::Seq { parent, .. }
        | Path::Map { parent, .. }
        | Path::Some { parent }
        | Path::NewtypeStruct { parent }
        | Path::NewtypeVariant { parent } => segments(parent),
    };
    match path {
        Path::Seq { index, .. } => out.push(index.to_string()),
        Path::Map { key, .. } => out.push(key.clone()),
        _ => {}
    }
    out
}

/// Whether a table path matches a [`Table`] pattern: dot-separated, `*` any one key.
fn matches(pattern: &str, table: &[String]) -> bool {
    let parts: Vec<&str> = match pattern {
        "" => vec![],
        p => p.split('.').collect(),
    };
    parts.len() == table.len() && parts.iter().zip(table).all(|(p, t)| *p == "*" || p == t)
}

/// The line `key` sits on, under `table`. A numeric segment indexes an array of tables.
fn line_of(text: &str, top: &toml::de::DeTable<'_>, table: &[String], key: &str) -> Option<usize> {
    use toml::de::DeValue;
    let mut here = top;
    for seg in table {
        let (_, value) = entry(here, seg)?;
        here = match value.get_ref() {
            DeValue::Table(t) => t,
            DeValue::Array(a) => match a.get(seg.parse::<usize>().ok()?)?.get_ref() {
                DeValue::Table(t) => t,
                _ => return None,
            },
            _ => return None,
        };
    }
    let (name, _) = entry(here, key)?;
    Some(text.get(..name.span().start)?.matches('\n').count() + 1)
}

/// The entry named `key` in a spanned table.
fn entry<'t, 'i>(
    t: &'t toml::de::DeTable<'i>,
    key: &str,
) -> Option<(
    &'t toml::Spanned<toml::de::DeString<'i>>,
    &'t toml::Spanned<toml::de::DeValue<'i>>,
)> {
    t.iter().find(|(name, _)| name.get_ref() == key)
}

/// The field names serde's derive gives `T`, read without deserializing anything.
///
/// The derive hands every struct's field list to `deserialize_struct`; this deserializer
/// takes the list and stops there, so a field with its own `try_from` or an untagged enum
/// is never reached. A type that is not a derived struct has no list and gets an empty one.
fn fields_of<T: DeserializeOwned>() -> &'static [&'static str] {
    match T::deserialize(Probe) {
        Err(Probed::Fields(fields)) => fields,
        _ => &[],
    }
}

struct Probe;

#[derive(Debug)]
enum Probed {
    Fields(&'static [&'static str]),
    Other,
}

impl std::fmt::Display for Probed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("probed")
    }
}

impl std::error::Error for Probed {}

impl serde::de::Error for Probed {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        Self::Other
    }
}

impl<'de> serde::Deserializer<'de> for Probe {
    type Error = Probed;

    fn deserialize_any<V: serde::de::Visitor<'de>>(self, _: V) -> Result<V::Value, Probed> {
        Err(Probed::Other)
    }

    fn deserialize_struct<V: serde::de::Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, Probed> {
        Err(Probed::Fields(fields))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier
        ignored_any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(config: Option<&str>, tonpa: Option<&str>) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
        if let Some(c) = config {
            std::fs::write(tmp.path().join(".yidam/config.toml"), c).unwrap();
        }
        if let Some(t) = tonpa {
            std::fs::write(crate::paths::tonpa_config_path(tmp.path()), t).unwrap();
        }
        tmp
    }

    #[test]
    fn absent_files_are_ok() {
        let tmp = repo(None, None);
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Ok, "{}", a.detail);
    }

    #[test]
    fn a_file_that_does_not_parse_fails_naming_the_file_and_the_line() {
        let tmp = repo(
            Some("[due]\nquestions_after = 3\n\nthis is not toml\n"),
            None,
        );
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Fail);
        assert!(
            a.detail.starts_with(".yidam/config.toml line 4,"),
            "{}",
            a.detail
        );
    }

    /// A strict table refuses at parse time, and serde's message names what it expected.
    #[test]
    fn an_unknown_key_in_a_strict_table_fails_with_the_expected_keys() {
        let tmp = repo(
            Some("[cluster]\nremote = \"x\"\nimage = \"y\"\nbrnach = \"z\"\n"),
            None,
        );
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Fail);
        assert!(
            a.detail.contains("line 4") && a.detail.contains("brnach"),
            "{}",
            a.detail
        );
    }

    #[test]
    fn a_misspelled_key_warns_with_the_line_and_the_near_miss() {
        let tmp = repo(
            Some("[lint]\nescalate_after = 2\n\n[due]\nquestons_after = 3\n"),
            None,
        );
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Warn);
        assert_eq!(
            a.detail,
            "1 unknown key(s): `[due] questons_after` (.yidam/config.toml line 5) — did you \
             mean `questions_after`?"
        );
        assert!(a.remedy.is_some());
    }

    #[test]
    fn an_unknown_top_level_key_with_no_near_miss_has_no_suggestion() {
        let tmp = repo(Some("colour = \"blue\"\n"), None);
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Warn);
        assert_eq!(
            a.detail,
            "1 unknown key(s): `colour` (.yidam/config.toml line 1)"
        );
    }

    #[test]
    fn a_dependency_key_tonpa_drops_warns() {
        let tmp = repo(
            None,
            Some("[dependencies.hydrology]\ngithub = \"o/r\"\ntagg = \"v1\"\n"),
        );
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Warn, "{}", a.detail);
        assert!(
            a.detail.contains(
                "`[dependencies.hydrology] tagg` (.yidam/tonpa.toml line 3) — did you mean `tag`?"
            ),
            "{}",
            a.detail
        );
    }

    #[test]
    fn a_tonpa_toml_that_does_not_parse_fails() {
        let tmp = repo(None, Some("[dependencies\n"));
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Fail);
        assert!(a.detail.contains("tonpa.toml"), "{}", a.detail);
    }

    #[test]
    fn the_probe_reads_a_derived_structs_fields() {
        assert!(fields_of::<crate::config::DueConfig>().contains(&"questions_after"));
        assert!(fields_of::<crate::config::YidamConfig>().contains(&"vault"));
    }

    /// Every table that drops an unknown key is in the list that suggests a spelling for it.
    ///
    /// Walks each field of the top-level struct, and of each listed table, and writes an
    /// unknown key under it: a key that comes back dropped names a lenient table, and the
    /// list must hold it. A key that fails to parse is a strict table or not a table at all.
    fn every_lenient_table_is_listed<T: DeserializeOwned>(tables: &[Table], file: &str) {
        let mut missing = vec![];
        let mut paths: Vec<String> = vec![String::new()];
        for (pattern, known) in tables {
            for field in known() {
                let path = match *pattern {
                    "" => field.to_string(),
                    p => format!("{p}.{field}"),
                };
                if !path.contains('*') {
                    paths.push(path);
                }
            }
        }
        for path in paths {
            let text = match path.as_str() {
                "" => "zz_probe = 1\n".to_string(),
                p => format!("[{p}]\nzz_probe = 1\n"),
            };
            let Ok(dropped) = ignored::<T>(&text, tables) else {
                continue;
            };
            for d in dropped {
                if !tables.iter().any(|(p, _)| matches(p, &d.table)) {
                    missing.push(d.table.join("."));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "lenient tables in {file} not listed: {missing:?}"
        );
    }

    #[test]
    fn every_lenient_config_table_is_listed() {
        every_lenient_table_is_listed::<crate::config::YidamConfig>(CONFIG_TABLES, "config.toml");
    }

    #[test]
    fn every_lenient_tonpa_table_is_listed() {
        every_lenient_table_is_listed::<crate::deps::TonpaConfig>(TONPA_TABLES, "tonpa.toml");
    }
}
