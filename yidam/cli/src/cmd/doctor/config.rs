use super::*;

/// Do `.yidam/config.toml` and `.yidam/tonpa.toml` parse (#2243)?
///
/// A config file that does not parse used to surface only through whichever command loaded
/// it first, and `vault` read past one with `unwrap_or_default`. Either is a `fail`: every
/// command that reads the file fails the same way.
///
/// Every table in both files refuses a key it does not know (#2246), so a misspelled key is
/// a parse error like any other. serde's message names the key and the keys it expected, and
/// [`crate::deps::toml_error`] puts it on its line. This check warned on such keys for the
/// one release before they were refused.
///
/// Where the pin names a later release than this binary, the key may be one that release added, so
/// the answer opens with that and the remedy starts with the install (#2592). A mistyped key looks
/// the same from here, so the remedy names the spelling too.
pub(super) fn check_config(root: &Path) -> Answer {
    let config_path = root.join(".yidam").join("config.toml");
    match std::fs::read_to_string(&config_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Answer::fail(format!("reading .yidam/config.toml: {e}"), None),
        Ok(text) => {
            if let Err(e) = toml::from_str::<crate::config::YidamConfig>(&text) {
                let said = format!(".yidam/config.toml {}", crate::deps::toml_error(&text, &e));
                if let Some(newer) =
                    crate::newer::cause(&e, &crate::newer::PinAt::Disk(root.to_path_buf()))
                {
                    return Answer::fail(
                        format!("{newer}: {said}"),
                        Some(&install_or_respell(root, &newer)),
                    );
                }
                return Answer::fail(
                    said,
                    Some("Fix the line named, then run `yidam doctor --only config` again."),
                );
            }
        }
    }

    // Parsed through the loader every other reader uses, so a refused dependency name fails
    // here as it fails there.
    if let Err(e) = crate::deps::load_config(&crate::paths::tonpa_config_path(root)) {
        let said = first_line(&format!("{e:#}"));
        return match e.downcast_ref::<crate::newer::NewerCorpus>() {
            Some(newer) => Answer::fail(said, Some(&install_or_respell(root, newer))),
            None => Answer::fail(said, Some("Fix the line named in .yidam/tonpa.toml.")),
        };
    }

    Answer::ok("every key is one this binary reads")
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

    /// The table that once read a typo as absent now fails on it, naming the line and the
    /// key it was meant to be (#2246).
    #[test]
    fn a_misspelled_key_fails_with_the_line_and_the_real_key() {
        let tmp = repo(
            Some("[lint]\nescalate_after = 2\n\n[due]\nquestons_after = 3\n"),
            None,
        );
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Fail);
        assert!(
            a.detail.starts_with(".yidam/config.toml line 5,")
                && a.detail.contains("questons_after")
                && a.detail.contains("questions_after"),
            "{}",
            a.detail
        );
        assert!(a.remedy.is_some());
    }

    #[test]
    fn an_unknown_top_level_key_fails() {
        let tmp = repo(Some("colour = \"blue\"\n"), None);
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Fail);
        assert!(
            a.detail.starts_with(".yidam/config.toml line 1,") && a.detail.contains("colour"),
            "{}",
            a.detail
        );
    }

    #[test]
    fn a_misspelled_dependency_key_fails() {
        let tmp = repo(
            None,
            Some("[dependencies.hydrology]\ngithub = \"o/r\"\ntagg = \"v1\"\n"),
        );
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Fail, "{}", a.detail);
        assert!(
            a.detail.contains("tonpa.toml")
                && a.detail.contains("line 3")
                && a.detail.contains("tagg"),
            "{}",
            a.detail
        );
    }

    /// Under a pin newer than this binary the key or the value may be a later release's, so the
    /// remedy is to install that before touching either (#2592, #2763).
    #[test]
    fn an_unknown_key_under_a_newer_pin_names_the_release_and_not_a_line_to_fix() {
        for (tmp, fault) in [
            (repo(Some("a_later_key = 1\n"), None), "a_later_key"),
            (repo(None, Some("a_later_key = 1\n")), "a_later_key"),
            (
                repo(Some("[schema]\nowner = \"a_later_word\"\n"), None),
                "a_later_word",
            ),
        ] {
            std::fs::write(
                tmp.path().join(MANIFEST),
                "[yidam]\nrelease = \"cli/v999.0.0\"\n",
            )
            .unwrap();
            let a = check_config(tmp.path());
            assert_eq!(a.verdict, Verdict::Fail);
            assert!(
                a.detail
                    .starts_with("this corpus is pinned to cli/v999.0.0,")
                    && a.detail.contains(fault),
                "{}",
                a.detail
            );
            assert_eq!(
                a.remedy.as_deref(),
                Some(
                    "install cli/v999.0.0; if it is still refused, check the spelling of the key \
                     and its value"
                )
            );
        }
    }

    #[test]
    fn a_tonpa_toml_that_does_not_parse_fails() {
        let tmp = repo(None, Some("[dependencies\n"));
        let a = check_config(tmp.path());
        assert_eq!(a.verdict, Verdict::Fail);
        assert!(a.detail.contains("tonpa.toml"), "{}", a.detail);
    }
}
