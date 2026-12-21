//! Every environment variable the CLI reads or sets, and the one way to read them (#2240).
//!
//! Two things live here. [`REGISTRY`] lists each variable with its kind, type, default and
//! whether its value is a secret, so a name is declared once and a gate or a reference page
//! can read the list. [`Env`] is a snapshot of an environment with typed readers that apply
//! one rule to every variable:
//!
//! - a value that is empty after trimming counts as unset;
//! - a value is handed back trimmed;
//! - an invalid value is an error that names the variable, never a silent default.
//!
//! The one exception is a variable whose unset state is the less safe one. `YIDAM_SERVE_TOKEN`
//! is marked [`Empty::Refused`], and its reader takes the value through [`Env::raw`] so an
//! empty token is refused where it would otherwise read as "no token".
//!
//! [`Env::process`] is the only read of this process's environment in the crate. A resolver
//! takes an `&Env`, so a test hands it [`Env::of`] and never sets a process-wide variable,
//! which two tests in one process cannot do independently.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Result};

/// What a variable is to the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A setting the CLI owns and reads.
    Input,
    /// A credential. Never printed, and never handed to a step's process.
    Credential,
    /// Set by the CLI on a calculator's or an elector's process. Never read as a CLI input.
    ChildContract,
    /// Read at build time, by `build.rs`.
    Build,
    /// Named by another tool (`AWS_*`, `GIT_*`, `HF_*`, XDG) and read here.
    ThirdParty,
}

/// The shape of a variable's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    String,
    Path,
    /// A positive whole number of seconds.
    Secs,
    /// `1` or `true`, `0` or `false`. Nothing else, and presence alone is not true.
    Flag,
    /// A positive whole number of something other than seconds.
    Count,
}

/// What an empty value means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Empty {
    /// The standard: empty after trimming is unset.
    Unset,
    /// An empty value is an error, because unset is the less safe state.
    Refused,
}

/// One environment variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Var {
    pub name: &'static str,
    pub kind: Kind,
    pub ty: Type,
    /// The value used when the variable is unset, where there is a fixed one.
    pub default: Option<&'static str>,
    /// Whether the value must never be printed.
    pub secret: bool,
    pub empty: Empty,
    /// The name this variable had before it was renamed, still read for one minor release.
    pub old_name: Option<&'static str>,
}

const fn var(name: &'static str, kind: Kind, ty: Type) -> Var {
    Var {
        name,
        kind,
        ty,
        default: None,
        secret: matches!(kind, Kind::Credential),
        empty: Empty::Unset,
        old_name: None,
    }
}

const fn renamed_from(mut v: Var, old: &'static str) -> Var {
    v.old_name = Some(old);
    v
}

// --- Names renamed in cli/v0.32.0 (#2247) ---
//
// Each old name is read with a warning, and reaches a child beside the new one (the cache when
// `pass_env` names either). Both stop in cli/v0.33.0. One place per name, so a gate can find them.

/// [`CACHE_DIR`]'s name before cli/v0.32.0.
pub const OLD_VAULT_CACHE: &str = "YIDAM_VAULT_CACHE";
/// [`ELECTOR_CONFIG_DIGEST`]'s name before cli/v0.32.0.
pub const OLD_ELECTOR_CONFIG: &str = "YIDAM_CONFIG";
/// The release that stops reading the old names.
pub const OLD_NAMES_UNTIL: &str = "cli/v0.33.0";

const fn with_default(mut v: Var, default: &'static str) -> Var {
    v.default = Some(default);
    v
}

// --- Inputs the CLI owns ---

/// The corpus a command reads, where `--root` is not given.
pub const ROOT: Var = var("YIDAM_ROOT", Kind::Input, Type::Path);
/// The contact address sent in the catalog fetcher's user agent.
pub const CONTACT: Var = var("YIDAM_CONTACT", Kind::Input, Type::String);
/// The bearer token `serve --http` requires. Empty is refused, not read as "no token".
pub const SERVE_TOKEN: Var = Var {
    secret: true,
    empty: Empty::Refused,
    ..var("YIDAM_SERVE_TOKEN", Kind::Input, Type::String)
};
/// How long a download may go without a byte.
pub const FETCH_IDLE_SECS: Var =
    with_default(var("YIDAM_FETCH_IDLE_SECS", Kind::Input, Type::Secs), "30");
/// How long a download may take in all.
pub const FETCH_TOTAL_SECS: Var = with_default(
    var("YIDAM_FETCH_TOTAL_SECS", Kind::Input, Type::Secs),
    "300",
);
/// The host a `github` tonpa dependency (`org/repo`) resolves against.
pub const GITHUB_URL: Var = with_default(
    var("YIDAM_GITHUB_URL", Kind::Input, Type::String),
    "https://github.com",
);
/// Where vault artifacts are cached on this machine.
///
/// Not `YIDAM_VAULT_CACHE_DIR`: a name under `YIDAM_VAULT_` reads as one of a vault's own
/// credentials. It is yidam's only machine-wide cache; the model cache is per corpus.
pub const CACHE_DIR: Var = renamed_from(
    var("YIDAM_CACHE_DIR", Kind::Input, Type::Path),
    OLD_VAULT_CACHE,
);
/// How many rounds an unattended run of the loop may take (#2406).
pub const BUDGET_ROUNDS: Var = var("YIDAM_BUDGET_ROUNDS", Kind::Input, Type::Count);
/// How many minutes an unattended run of the loop may take (#2406).
pub const BUDGET_MINUTES: Var = var("YIDAM_BUDGET_MINUTES", Kind::Input, Type::Count);

// --- Credentials ---

pub const AWS_ACCESS_KEY_ID: Var = var("AWS_ACCESS_KEY_ID", Kind::Credential, Type::String);
pub const AWS_SECRET_ACCESS_KEY: Var = var("AWS_SECRET_ACCESS_KEY", Kind::Credential, Type::String);
pub const AWS_SESSION_TOKEN: Var = var("AWS_SESSION_TOKEN", Kind::Credential, Type::String);
pub const AWS_ROLE_ARN: Var = var("AWS_ROLE_ARN", Kind::Credential, Type::String);
pub const AWS_WEB_IDENTITY_TOKEN_FILE: Var =
    var("AWS_WEB_IDENTITY_TOKEN_FILE", Kind::Credential, Type::Path);
pub const AWS_ROLE_SESSION_NAME: Var = var("AWS_ROLE_SESSION_NAME", Kind::Credential, Type::String);

/// The prefix of a vault's own credentials: `YIDAM_VAULT_<NAME>_`.
pub const VAULT_PREFIX: &str = "YIDAM_VAULT_";
/// The prefix of the remote index's own credentials.
pub const INDEX_PREFIX: &str = "YIDAM_INDEX_";
/// The prefix of the AWS SDK's variables, honoured where a scope is ambient.
pub const AWS_PREFIX: &str = "AWS_";

/// Every prefix a credential is read under. A name under one reaches a step or an elector only
/// when its declaration names it in `pass_env` (RFC-0082).
pub const CREDENTIAL_PREFIXES: &[&str] = &[AWS_PREFIX, VAULT_PREFIX, INDEX_PREFIX];

/// What follows a credential prefix. `<prefix><suffix>` is a name a scope may read.
pub const CREDENTIAL_SUFFIXES: &[&str] = &[
    "ACCESS_KEY_ID",
    "SECRET_ACCESS_KEY",
    "SESSION_TOKEN",
    "ROLE_ARN",
    "WEB_IDENTITY_TOKEN_FILE",
    "ROLE_SESSION_NAME",
];

// --- Named by other tools ---

pub const AWS_ENDPOINT_URL_STS: Var = var("AWS_ENDPOINT_URL_STS", Kind::ThirdParty, Type::String);
pub const AWS_REGION: Var = var("AWS_REGION", Kind::ThirdParty, Type::String);
pub const AWS_DEFAULT_REGION: Var = var("AWS_DEFAULT_REGION", Kind::ThirdParty, Type::String);
pub const XDG_CACHE_HOME: Var = var("XDG_CACHE_HOME", Kind::ThirdParty, Type::Path);
pub const HOME: Var = var("HOME", Kind::ThirdParty, Type::Path);
pub const PATH: Var = var("PATH", Kind::ThirdParty, Type::String);
/// Where the embedding model's files are cached, below `[index] cache_dir`.
pub const FASTEMBED_CACHE_DIR: Var = var("FASTEMBED_CACHE_DIR", Kind::ThirdParty, Type::Path);
pub const HF_HOME: Var = var("HF_HOME", Kind::ThirdParty, Type::Path);
/// The ONNX Runtime library an Intel Mac build loads.
pub const ORT_DYLIB_PATH: Var = with_default(
    var("ORT_DYLIB_PATH", Kind::ThirdParty, Type::Path),
    "libonnxruntime.dylib",
);
pub const GIT_INDEX_FILE: Var = var("GIT_INDEX_FILE", Kind::ThirdParty, Type::Path);
pub const GIT_SSH_COMMAND: Var = var("GIT_SSH_COMMAND", Kind::ThirdParty, Type::String);
pub const GIT_SSH: Var = var("GIT_SSH", Kind::ThirdParty, Type::String);

// --- What a step or an elector is handed besides its contract (RFC-0082, #2245) ---

/// The names a step's or an elector's process is handed from the caller's environment without
/// declaring them. Everything else is cleared, and a declaration adds to this with `pass_env`.
///
/// Enough to find an interpreter and run it the way the caller's shell would: where programs
/// are, a home, a scratch directory, the locale, the time zone and the terminal. Nothing here
/// names data or a credential.
pub const CHILD_BASE: &[&str] = &["PATH", "HOME", "TMPDIR", "LANG", "TZ", "TERM"];

/// The prefixes of the base names: the locale categories, `LC_ALL` among them.
pub const CHILD_BASE_PREFIXES: &[&str] = &["LC_"];

// --- The step contract: set on a calculator's process ---

pub const STEP_IN: Var = var("YIDAM_IN", Kind::ChildContract, Type::Path);
pub const STEP_OUT: Var = var("YIDAM_OUT", Kind::ChildContract, Type::Path);
pub const STEP: Var = var("YIDAM_STEP", Kind::ChildContract, Type::String);
pub const STEP_INPUT_COMMIT: Var = var("YIDAM_INPUT_COMMIT", Kind::ChildContract, Type::String);
pub const STEP_GRAPH: Var = var("YIDAM_GRAPH", Kind::ChildContract, Type::Path);
pub const STEP_TABLES: Var = var("YIDAM_TABLES", Kind::ChildContract, Type::Path);

// --- The elector contract: set on an elector's process ---

pub const ELECTOR_SEAT: Var = var("YIDAM_SEAT", Kind::ChildContract, Type::String);
pub const ELECTOR_QUESTION: Var = var("YIDAM_QUESTION", Kind::ChildContract, Type::String);
pub const ELECTOR_POSITION: Var = var("YIDAM_POSITION", Kind::ChildContract, Type::String);
pub const ELECTOR_MODEL: Var = var("YIDAM_MODEL", Kind::ChildContract, Type::String);
pub const ELECTOR_MODEL_VERSION: Var =
    var("YIDAM_MODEL_VERSION", Kind::ChildContract, Type::String);
/// The digest of the seat's declaration. Not a config path, which the old name read as.
pub const ELECTOR_CONFIG_DIGEST: Var = renamed_from(
    var("YIDAM_CONFIG_DIGEST", Kind::ChildContract, Type::String),
    OLD_ELECTOR_CONFIG,
);

// --- Build ---

/// The commit a build reports. Read by `build.rs`, which cannot use this module.
pub const BUILD_COMMIT: Var = var("YIDAM_BUILD_COMMIT", Kind::Build, Type::String);

/// Every variable above. A test holds this list to the constants in this file.
pub const REGISTRY: &[&Var] = &[
    &ROOT,
    &CONTACT,
    &SERVE_TOKEN,
    &FETCH_IDLE_SECS,
    &FETCH_TOTAL_SECS,
    &GITHUB_URL,
    &CACHE_DIR,
    &BUDGET_ROUNDS,
    &BUDGET_MINUTES,
    &AWS_ACCESS_KEY_ID,
    &AWS_SECRET_ACCESS_KEY,
    &AWS_SESSION_TOKEN,
    &AWS_ROLE_ARN,
    &AWS_WEB_IDENTITY_TOKEN_FILE,
    &AWS_ROLE_SESSION_NAME,
    &AWS_ENDPOINT_URL_STS,
    &AWS_REGION,
    &AWS_DEFAULT_REGION,
    &XDG_CACHE_HOME,
    &HOME,
    &PATH,
    &FASTEMBED_CACHE_DIR,
    &HF_HOME,
    &ORT_DYLIB_PATH,
    &GIT_INDEX_FILE,
    &GIT_SSH_COMMAND,
    &GIT_SSH,
    &STEP_IN,
    &STEP_OUT,
    &STEP,
    &STEP_INPUT_COMMIT,
    &STEP_GRAPH,
    &STEP_TABLES,
    &ELECTOR_SEAT,
    &ELECTOR_QUESTION,
    &ELECTOR_POSITION,
    &ELECTOR_MODEL,
    &ELECTOR_MODEL_VERSION,
    &ELECTOR_CONFIG_DIGEST,
    &BUILD_COMMIT,
];

/// Say once per process that `old` was read in place of `new`.
fn warn_renamed(old: &'static str, new: &'static str) {
    use std::collections::BTreeSet;
    use std::sync::{Mutex, OnceLock};
    static WARNED: OnceLock<Mutex<BTreeSet<&'static str>>> = OnceLock::new();
    let first = WARNED
        .get_or_init(Default::default)
        .lock()
        .map(|mut seen| seen.insert(old))
        .unwrap_or(false);
    if first {
        eprintln!(
            "warning: {old} is renamed {new}, and {OLD_NAMES_UNTIL} stops reading {old}. Set \
             {new} instead."
        );
    }
}

/// A snapshot of an environment.
///
/// Owned and cheap to clone, so it can sit in a struct that outlives the call that built it.
#[derive(Debug, Clone, Default)]
pub struct Env(Arc<BTreeMap<String, OsString>>);

impl Env {
    /// This process's environment, as it stands now.
    ///
    /// A variable whose name is not UTF-8 is left out: nothing here could ask for it.
    pub fn process() -> Self {
        Self(Arc::new(
            std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v)))
                .collect(),
        ))
    }

    /// An environment holding exactly these pairs.
    pub fn of<K: AsRef<str>, V: AsRef<OsStr>>(pairs: &[(K, V)]) -> Self {
        Self(Arc::new(
            pairs
                .iter()
                .map(|(k, v)| (k.as_ref().to_string(), v.as_ref().to_os_string()))
                .collect(),
        ))
    }

    /// The names set here, empty values included.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The value set under `name`, exactly as set. For handing a variable on to a child whose
    /// declaration names it, where the name is the declaration's and not a [`Var`].
    pub fn raw_named(&self, name: &str) -> Option<&OsStr> {
        self.0.get(name).map(OsString::as_os_str)
    }

    /// The value exactly as set, with no rule applied.
    ///
    /// For a variable marked [`Empty::Refused`], whose reader must tell empty from unset, and
    /// for one such as `PATH` whose value is not a single string.
    pub fn raw(&self, var: &Var) -> Option<&OsStr> {
        self.get(var).map(OsString::as_os_str)
    }

    /// The value under `var`'s name or, where that is unset or blank, under its old name.
    ///
    /// Reading the old name warns on stderr, once per name in a process, so a renamed variable
    /// keeps working for a release and says what to set instead (#2247).
    fn get(&self, var: &Var) -> Option<&OsString> {
        let blank = |v: &OsString| v.to_str().is_some_and(|t| t.trim().is_empty());
        let current = self.0.get(var.name);
        if current.is_some_and(|v| !blank(v)) {
            return current;
        }
        let Some(old) = var.old_name else {
            return current;
        };
        match self.0.get(old).filter(|v| !blank(v)) {
            Some(v) => {
                warn_renamed(old, var.name);
                Some(v)
            }
            None => current,
        }
    }

    /// Which name `var`'s value comes from: its own, its old one, or neither.
    pub fn source(&self, var: &Var) -> Option<&'static str> {
        let blank = |v: &OsString| v.to_str().is_some_and(|t| t.trim().is_empty());
        if self.0.get(var.name).is_some_and(|v| !blank(v)) {
            return Some(var.name);
        }
        var.old_name
            .filter(|old| self.0.get(*old).is_some_and(|v| !blank(v)))
    }

    /// A string, trimmed. Empty is unset; a value that is not UTF-8 is an error.
    pub fn string(&self, var: &Var) -> Result<Option<String>> {
        let Some(raw) = self.get(var) else {
            return Ok(None);
        };
        let Some(text) = raw.to_str() else {
            bail!("{} is not valid UTF-8; set it again or unset it", var.name);
        };
        let text = text.trim();
        Ok((!text.is_empty()).then(|| text.to_string()))
    }

    /// A path. Empty after trimming is unset.
    ///
    /// Infallible, because a path need not be UTF-8: one that is not is used as it is set.
    pub fn path(&self, var: &Var) -> Option<PathBuf> {
        let raw = self.get(var)?;
        match raw.to_str() {
            Some(text) => {
                let text = text.trim();
                (!text.is_empty()).then(|| PathBuf::from(text))
            }
            None => Some(PathBuf::from(raw)),
        }
    }

    /// A positive whole number of seconds.
    pub fn secs(&self, var: &Var) -> Result<Option<Duration>> {
        let Some(text) = self.string(var)? else {
            return Ok(None);
        };
        match text.parse::<u32>() {
            Ok(n) if n > 0 => Ok(Some(Duration::from_secs(u64::from(n)))),
            _ => bail!(
                "{} is {text:?}; set it to a positive whole number of seconds (at most {})",
                var.name,
                u32::MAX
            ),
        }
    }

    /// A positive whole number.
    pub fn count(&self, var: &Var) -> Result<Option<u32>> {
        let Some(text) = self.string(var)? else {
            return Ok(None);
        };
        match text.parse::<u32>() {
            Ok(n) if n > 0 => Ok(Some(n)),
            _ => bail!(
                "{} is {text:?}; set it to a positive whole number (at most {})",
                var.name,
                u32::MAX
            ),
        }
    }

    /// A boolean: `1` or `true`, `0` or `false`. Anything else is an error.
    pub fn flag(&self, var: &Var) -> Result<Option<bool>> {
        match self.string(var)?.as_deref() {
            None => Ok(None),
            Some("1" | "true") => Ok(Some(true)),
            Some("0" | "false") => Ok(Some(false)),
            Some(other) => bail!(
                "{} is {other:?}; set it to 1, true, 0 or false, or unset it",
                var.name
            ),
        }
    }

    /// A variable whose name is built at run time, trimmed, with empty as unset.
    ///
    /// For the credential families (`<prefix><suffix>`) and for the variables a source pack's
    /// `auth` declares. A name known at compile time has a [`Var`] and a typed reader. A value
    /// that is not UTF-8 reads as unset, as it cannot be a key, a role or a header.
    pub fn named(&self, name: &str) -> Option<String> {
        let text = self.0.get(name)?.to_str()?.trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const T: Var = var("T", Kind::Input, Type::String);

    fn one(value: &str) -> Env {
        Env::of(&[("T", value)])
    }

    #[test]
    fn a_value_that_is_empty_after_trimming_is_unset_for_every_reader() {
        for blank in ["", " ", "\t\n"] {
            let env = one(blank);
            assert_eq!(env.string(&T).unwrap(), None, "{blank:?}");
            assert_eq!(env.path(&T), None, "{blank:?}");
            assert_eq!(env.secs(&T).unwrap(), None, "{blank:?}");
            assert_eq!(env.flag(&T).unwrap(), None, "{blank:?}");
            assert_eq!(env.count(&T).unwrap(), None, "{blank:?}");
            assert_eq!(env.named("T"), None, "{blank:?}");
            // The raw reader is the one that still sees it.
            assert!(env.raw(&T).is_some(), "{blank:?}");
        }
        let unset = Env::default();
        assert_eq!(unset.string(&T).unwrap(), None);
        assert_eq!(unset.raw(&T), None);
    }

    #[test]
    fn a_count_is_a_positive_whole_number_and_nothing_else() {
        assert_eq!(one(" 5 ").count(&T).unwrap(), Some(5));
        for bad in ["0", "-1", "1.5", "five", "30m"] {
            let err = one(bad).count(&T).unwrap_err().to_string();
            assert!(err.contains("T is"), "{bad:?}: {err}");
            assert!(err.contains("positive whole number"), "{bad:?}: {err}");
        }
    }

    #[test]
    fn a_value_comes_back_trimmed() {
        let env = one("  /srv/corpus \n");
        assert_eq!(env.string(&T).unwrap().as_deref(), Some("/srv/corpus"));
        assert_eq!(env.path(&T), Some(PathBuf::from("/srv/corpus")));
        assert_eq!(env.named("T").as_deref(), Some("/srv/corpus"));
    }

    #[test]
    fn seconds_are_a_positive_whole_number_or_an_error_naming_the_variable() {
        assert_eq!(one(" 45 ").secs(&T).unwrap(), Some(Duration::from_secs(45)));
        for bad in ["0", "-1", "1.5", "soon", "30s"] {
            let err = one(bad).secs(&T).unwrap_err().to_string();
            assert!(err.starts_with("T is "), "{bad}: {err}");
            assert!(err.contains(bad), "{bad}: {err}");
        }
    }

    #[test]
    fn a_flag_is_one_of_four_words_and_presence_alone_is_not_true() {
        assert_eq!(one("1").flag(&T).unwrap(), Some(true));
        assert_eq!(one("true").flag(&T).unwrap(), Some(true));
        assert_eq!(one("0").flag(&T).unwrap(), Some(false));
        assert_eq!(one("false").flag(&T).unwrap(), Some(false));
        for bad in ["yes", "TRUE", "on", "2"] {
            let err = one(bad).flag(&T).unwrap_err().to_string();
            assert!(err.starts_with("T is "), "{bad}: {err}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_string_that_is_not_utf8_is_an_error_and_a_path_is_kept() {
        use std::os::unix::ffi::OsStrExt;
        let bytes = OsStr::from_bytes(b"/srv/\xff");
        let env = Env::of(&[("T", bytes)]);
        let err = env.string(&T).unwrap_err().to_string();
        assert!(err.contains("T is not valid UTF-8"), "{err}");
        assert_eq!(env.path(&T), Some(PathBuf::from(bytes)));
        assert_eq!(env.named("T"), None);
    }

    #[test]
    fn names_lists_what_is_set() {
        let env = Env::of(&[("B", "1"), ("A", "")]);
        assert_eq!(env.names().collect::<Vec<_>>(), ["A", "B"]);
    }

    #[test]
    fn the_registry_names_each_variable_once() {
        let names: BTreeSet<&str> = REGISTRY.iter().map(|v| v.name).collect();
        assert_eq!(names.len(), REGISTRY.len(), "a name is registered twice");
    }

    /// A constant left out of [`REGISTRY`] is a variable no gate or reference page will see.
    #[test]
    fn every_constant_in_this_file_is_registered() {
        let source = include_str!("env.rs");
        let declared: Vec<&str> = source
            .lines()
            .filter_map(|l| l.strip_prefix("pub const "))
            .filter_map(|l| l.split_once(": Var"))
            .map(|(ident, _)| ident)
            .collect();
        assert!(declared.len() > 30, "the scan found {declared:?}");
        let listed = source
            .split_once("pub const REGISTRY")
            .and_then(|(_, rest)| rest.split_once("];"))
            .map(|(body, _)| body)
            .expect("the registry is in this file");
        let missing: Vec<&&str> = declared
            .iter()
            .filter(|ident| !listed.contains(&format!("    &{ident},\n")))
            .collect();
        assert!(missing.is_empty(), "not in REGISTRY: {missing:?}");
        assert_eq!(declared.len(), REGISTRY.len());
    }

    #[test]
    fn a_secret_is_a_credential_or_the_serve_token() {
        for v in REGISTRY {
            let expected = v.kind == Kind::Credential || v.name == SERVE_TOKEN.name;
            assert_eq!(v.secret, expected, "{}", v.name);
        }
    }

    #[test]
    fn only_the_serve_token_refuses_an_empty_value() {
        let refused: Vec<&str> = REGISTRY
            .iter()
            .filter(|v| v.empty == Empty::Refused)
            .map(|v| v.name)
            .collect();
        assert_eq!(refused, [SERVE_TOKEN.name]);
    }

    #[test]
    fn a_credential_prefix_is_never_a_registered_input() {
        // A name under a credential prefix reads as a credential and reaches a step only when
        // declared. The vault cache sat under one until it was renamed (#2247).
        let shared: Vec<&str> = REGISTRY
            .iter()
            .filter(|v| v.kind == Kind::Input)
            .filter(|v| CREDENTIAL_PREFIXES.iter().any(|p| v.name.starts_with(p)))
            .map(|v| v.name)
            .collect();
        assert_eq!(shared, Vec::<&str>::new());
    }

    const NEW: Var = renamed_from(var("NEW", Kind::Input, Type::Path), "OLD");

    #[test]
    fn a_renamed_variable_reads_its_old_name_when_the_new_one_is_unset_or_blank() {
        let env = Env::of(&[("OLD", "/old")]);
        assert_eq!(env.path(&NEW), Some(PathBuf::from("/old")));
        assert_eq!(env.source(&NEW), Some("OLD"));
        let env = Env::of(&[("OLD", "/old"), ("NEW", " ")]);
        assert_eq!(env.path(&NEW), Some(PathBuf::from("/old")));
        let env = Env::of(&[("OLD", "/old"), ("NEW", "/new")]);
        assert_eq!(env.path(&NEW), Some(PathBuf::from("/new")));
        assert_eq!(env.source(&NEW), Some("NEW"));
        let env = Env::of(&[("OLD", "")]);
        assert_eq!(env.path(&NEW), None);
        assert_eq!(env.source(&NEW), None);
    }

    #[test]
    fn only_the_renamed_variables_have_an_old_name() {
        let renamed: Vec<(&str, &str)> = REGISTRY
            .iter()
            .filter_map(|v| Some((v.name, v.old_name?)))
            .collect();
        assert_eq!(
            renamed,
            [
                (CACHE_DIR.name, OLD_VAULT_CACHE),
                (ELECTOR_CONFIG_DIGEST.name, OLD_ELECTOR_CONFIG)
            ]
        );
    }
}
