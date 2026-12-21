use super::*;

use crate::env::{Env, Var};

/// Which settings come from the environment here, and from where (#2243)?
///
/// Each setting a variable can move is listed with the value in effect and its source: a
/// flag, a variable, `.yidam/config.toml`, or the default. Credentials are named by the
/// variable they come from and never by value, as [`check_vault`] names them.
///
/// A value that does not read is a `fail` naming the variable, because every command that
/// reads it fails the same way. A vault cache with nowhere to go is a `warn`, as in `vault`.
pub(super) fn check_env(
    root: &Path,
    config: &crate::config::Config,
    root_from: &str,
    env: &Env,
) -> Answer {
    let config = config.lenient();
    let mut settings = vec![format!("root from {root_from}")];
    let mut warning: Option<String> = None;

    match crate::vault::Cache::resolve(env) {
        Ok(cache) => settings.push(format!(
            "vault cache {} ({})",
            cache.root().display(),
            first_set(
                env,
                &[
                    &crate::env::CACHE_DIR,
                    &crate::env::XDG_CACHE_HOME,
                    &crate::env::HOME
                ]
            )
            .unwrap_or("default")
        )),
        Err(e) => warning = Some(first_line(&e.to_string())),
    }

    #[cfg(feature = "vector-read")]
    {
        let dir = crate::embedding::cache_dir(root, &config.index, env);
        let from = match (
            &config.index.cache_dir,
            env.path(&crate::env::FASTEMBED_CACHE_DIR),
        ) {
            (Some(_), _) => "`[index] cache_dir`",
            (None, Some(_)) => crate::env::FASTEMBED_CACHE_DIR.name,
            (None, None) => "default",
        };
        let mut line = format!("model cache {} ({from})", dir.display());
        if env.path(&crate::env::HF_HOME).is_some() {
            line.push_str(", though HF_HOME is set and fastembed prefers it");
        }
        settings.push(line);
    }

    #[cfg(feature = "tonpa")]
    {
        let mut limits = vec![];
        for (var, what) in [
            (&crate::env::FETCH_IDLE_SECS, "idle"),
            (&crate::env::FETCH_TOTAL_SECS, "total"),
        ] {
            match seconds(env, var) {
                Ok(s) => limits.push(format!("{s} {what}")),
                Err(e) => {
                    return Answer::fail(
                        first_line(&e.to_string()),
                        Some("Unset it, or set it to a positive whole number of seconds."),
                    )
                }
            }
        }
        settings.push(format!("fetch limits {}", limits.join(", ")));
    }

    // Vault credentials, by the variable each comes from. A vault whose credentials do not
    // resolve is `vault`'s finding, and is not repeated here.
    if let Ok(vaults) = crate::vault::resolve(&config.vault, root) {
        for (name, cfg) in vaults.iter() {
            if !cfg.url.trim().starts_with("s3://") {
                continue;
            }
            if let Ok(origin) = crate::vault::credentials_available(name, env) {
                if !origin.is_empty() {
                    settings.push(format!("vault `{name}` credentials from {origin}"));
                }
            }
        }
    }

    match warning {
        Some(w) => Answer::warn(
            format!("{w}; {}", settings.join("; ")),
            Some("Set YIDAM_CACHE_DIR to say where artifacts should live."),
        ),
        None => Answer::ok(settings.join("; ")),
    }
}

/// The first of `vars` that is set, by name.
fn first_set(env: &Env, vars: &[&Var]) -> Option<&'static str> {
    vars.iter().find_map(|v| env.source(v))
}

/// A seconds variable as `30s (default)` or `45s (YIDAM_FETCH_IDLE_SECS)`.
#[cfg(feature = "tonpa")]
fn seconds(env: &Env, var: &Var) -> anyhow::Result<String> {
    Ok(match env.secs(var)? {
        Some(d) => format!("{}s ({})", d.as_secs(), var.name),
        None => format!("{}s (default)", var.default.unwrap_or("?")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
        tmp
    }

    #[test]
    fn each_setting_names_its_source() {
        let tmp = repo();
        let env = Env::of(&[("HOME", "/home/you")]);
        let a = check_env(
            tmp.path(),
            &crate::config::Config::at(tmp.path()),
            "the working directory",
            &env,
        );
        assert_eq!(a.verdict, Verdict::Ok, "{}", a.detail);
        assert!(
            a.detail.starts_with("root from the working directory; "),
            "{}",
            a.detail
        );
        assert!(
            a.detail
                .contains("vault cache /home/you/.cache/yidam/vault (HOME)"),
            "{}",
            a.detail
        );
        #[cfg(feature = "tonpa")]
        assert!(
            a.detail
                .contains("fetch limits 30s (default) idle, 300s (default) total"),
            "{}",
            a.detail
        );
        #[cfg(feature = "vector-read")]
        assert!(
            a.detail.contains("(default)") && a.detail.contains("model cache "),
            "{}",
            a.detail
        );
    }

    #[test]
    fn a_variable_wins_over_the_default_and_says_so() {
        let tmp = repo();
        let env = Env::of(&[
            ("HOME", "/home/you"),
            ("YIDAM_CACHE_DIR", "/scratch/vault"),
            ("YIDAM_FETCH_IDLE_SECS", "45"),
            ("FASTEMBED_CACHE_DIR", "/models"),
        ]);
        let a = check_env(
            tmp.path(),
            &crate::config::Config::at(tmp.path()),
            "YIDAM_ROOT",
            &env,
        );
        assert!(a.detail.contains("root from YIDAM_ROOT"), "{}", a.detail);
        assert!(
            a.detail
                .contains("vault cache /scratch/vault (YIDAM_CACHE_DIR)"),
            "{}",
            a.detail
        );
        #[cfg(feature = "tonpa")]
        assert!(
            a.detail.contains("45s (YIDAM_FETCH_IDLE_SECS) idle"),
            "{}",
            a.detail
        );
        #[cfg(feature = "vector-read")]
        assert!(
            a.detail
                .contains("model cache /models (FASTEMBED_CACHE_DIR)"),
            "{}",
            a.detail
        );
    }

    #[cfg(feature = "tonpa")]
    #[test]
    fn a_value_that_does_not_read_fails_naming_the_variable() {
        let tmp = repo();
        let env = Env::of(&[("HOME", "/home/you"), ("YIDAM_FETCH_TOTAL_SECS", "soon")]);
        let a = check_env(
            tmp.path(),
            &crate::config::Config::at(tmp.path()),
            "the working directory",
            &env,
        );
        assert_eq!(a.verdict, Verdict::Fail);
        assert!(
            a.detail.starts_with("YIDAM_FETCH_TOTAL_SECS is"),
            "{}",
            a.detail
        );
    }

    #[test]
    fn no_cache_directory_warns() {
        let tmp = repo();
        let a = check_env(
            tmp.path(),
            &crate::config::Config::at(tmp.path()),
            "the working directory",
            &Env::default(),
        );
        assert_eq!(a.verdict, Verdict::Warn, "{}", a.detail);
        assert!(a.detail.contains("YIDAM_CACHE_DIR"), "{}", a.detail);
    }

    /// The old name still answers until cli/v0.33.0, and the report names it (#2247).
    #[test]
    fn the_old_cache_name_is_named_where_it_is_what_is_read() {
        let tmp = repo();
        let env = Env::of(&[("HOME", "/home/you"), ("YIDAM_VAULT_CACHE", "/scratch/old")]);
        let a = check_env(
            tmp.path(),
            &crate::config::Config::at(tmp.path()),
            "the working directory",
            &env,
        );
        assert!(
            a.detail
                .contains("vault cache /scratch/old (YIDAM_VAULT_CACHE)"),
            "{}",
            a.detail
        );
    }

    /// A credential is named by its variable, and its value never reaches the report.
    #[cfg(feature = "vault-s3")]
    #[test]
    fn a_credential_is_named_and_never_printed() {
        let tmp = repo();
        std::fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[vault.default]\nurl = \"s3://bucket/prefix\"\naudience = \"The sangha.\"\n",
        )
        .unwrap();
        let env = Env::of(&[
            ("HOME", "/home/you"),
            ("YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID", "AKIAEXAMPLEKEYID"),
            ("YIDAM_VAULT_DEFAULT_SECRET_ACCESS_KEY", "s3cr3t-value"),
        ]);
        let a = check_env(
            tmp.path(),
            &crate::config::Config::at(tmp.path()),
            "the working directory",
            &env,
        );
        assert!(
            a.detail
                .contains("vault `default` credentials from YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID"),
            "{}",
            a.detail
        );
        assert!(!a.detail.contains("s3cr3t-value") && !a.detail.contains("AKIAEXAMPLEKEYID"));
    }
}
