//! Which public names are not promised, and which are going away (#2536, RFC-0099 D1).
//!
//! [`SURFACES`] is the one place a command, a flag, a key of a file or an environment variable is
//! marked `experimental` or deprecated. A name it does not list is `stable`. A table and not
//! clap metadata, because a key and a variable have no clap entry to carry a tier.
//!
//! What reads it:
//!
//! - [`mark`] puts the mark in front of a command's or a flag's description, before `main.rs`
//!   renders any help, so `--help`, `--help-all` and `yidam <command> --help` all have it.
//! - `help::render` lists the experimental commands of `--help-all` in a group of their own.
//! - [`warn`] and [`warn_keys`] print one line on stderr when a deprecated name is used. An
//!   experimental one prints nothing (RFC-0099 D1). Each
//!   process does, so a command that runs yidam again (`gates run`, `--staged`) can repeat the line
//!   for a variable or a key.
//! - `surface_roster.rs` takes the roster's `tier` and `deprecated` columns from it.
//! - `tests/gates/surface_tiers.rs` holds `docs/cli-reference.md` to it, holds every entry to a
//!   name that exists, and fails once a deprecated name outlives its release.
//!
//! A command's entry covers its subcommands and flags, and a key's covers the keys below it
//! in the same file. A report has no entry: one from an experimental command is experimental whole, and the
//! roster gives each of its fields that tier. A path below a field that several commands emit is
//! one name there, and is experimental only where all of them are.

use std::collections::BTreeSet;
use std::sync::Mutex;

use clap::parser::ValueSource;
use clap::{Arg, ArgMatches, Command};

use crate::env::Env;

/// What a name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Command,
    Flag,
    /// A key of `.yidam/config.toml`.
    Config,
    /// A key of a binding, `.yidam/intersections/<name>.toml` with a `[subject]`.
    Binding,
    /// A key of a collation, the same file with a `[template]`.
    Collation,
    /// A key of `.yidam/tonpa.toml`.
    Tonpa,
    /// A key of a `role.toml`.
    Role,
    /// A key of a role's fixture.
    Fixture,
    /// A key of `.yidam/capabilities.toml`.
    Capabilities,
    /// A key of `.yidam/gathers/<name>.toml`.
    Gather,
    /// A key of `.yidam/sangha/dispatch/<name>.toml`.
    Dispatch,
    /// A key of `.yidam/authorship.yml`.
    Authorship,
    /// A key of `.yidam/warehouse/feeds/<feed>.yml`.
    Feed,
    /// A key of a source pack's `pack.toml`.
    Pack,
    /// A key of `.yidam/corpus/corpus.toml`.
    Corpus,
    /// A key of the file `serve --oauth` names.
    Oauth,
    /// A key of `.yidam/corpus/universal.yml`.
    Universal,
    /// A key of `.yidam/bench/questions.yml`.
    Questions,
    /// A key of `.yidam/bench/goals.yml`.
    Goals,
    /// A key of `.yidam/decisions/kuten.yml`.
    Kuten,
    Environment,
}

impl Kind {
    /// Every kind that is a key of a file, in the roster's order. Its schema is
    /// `surface/<section>.schema.json`, and `config`'s is `sadhana/config.schema.json`.
    pub const FILES: [Self; 18] = [
        Self::Config,
        Self::Binding,
        Self::Collation,
        Self::Tonpa,
        Self::Role,
        Self::Fixture,
        Self::Capabilities,
        Self::Gather,
        Self::Dispatch,
        Self::Authorship,
        Self::Feed,
        Self::Pack,
        Self::Corpus,
        Self::Oauth,
        Self::Universal,
        Self::Questions,
        Self::Goals,
        Self::Kuten,
    ];

    /// Whether this is a key of a file, written as a path: a table covers the keys below it.
    fn is_key(self) -> bool {
        Self::FILES.contains(&self)
    }

    /// Whether the file is YAML. Every other is TOML.
    fn is_yaml(self) -> bool {
        matches!(
            self,
            Self::Authorship
                | Self::Feed
                | Self::Universal
                | Self::Questions
                | Self::Goals
                | Self::Kuten
        )
    }

    /// The roster section that lists this kind.
    pub fn section(self) -> &'static str {
        match self {
            Self::Command => "commands",
            Self::Flag => "flags",
            Self::Config => "config",
            Self::Binding => "binding",
            Self::Collation => "collation",
            Self::Tonpa => "tonpa",
            Self::Role => "role",
            Self::Fixture => "fixture",
            Self::Capabilities => "capabilities",
            Self::Gather => "gather",
            Self::Dispatch => "dispatch",
            Self::Authorship => "authorship",
            Self::Feed => "feed",
            Self::Pack => "pack",
            Self::Corpus => "corpus",
            Self::Oauth => "oauth",
            Self::Universal => "universal",
            Self::Questions => "questions",
            Self::Goals => "goals",
            Self::Kuten => "kuten",
            Self::Environment => "environment",
        }
    }

    /// The word for it, on stderr and in the reference page's table.
    pub fn label(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Flag => "flag",
            Self::Config => "config key",
            Self::Binding => "binding key",
            Self::Collation => "collation key",
            Self::Tonpa => "tonpa.toml key",
            Self::Role => "role key",
            Self::Fixture => "fixture key",
            Self::Capabilities => "capabilities key",
            Self::Gather => "gather key",
            Self::Dispatch => "dispatch key",
            Self::Authorship => "authorship key",
            Self::Feed => "feed key",
            Self::Pack => "pack.toml key",
            Self::Corpus => "corpus.toml key",
            Self::Oauth => "OAuth file key",
            Self::Universal => "universal.yml key",
            Self::Questions => "questions.yml key",
            Self::Goals => "goals.yml key",
            Self::Kuten => "kuten.yml key",
            Self::Environment => "environment variable",
        }
    }
}

/// How much a name is promised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// A minor only adds to it. It leaves at a major, after a release that shipped it deprecated.
    Stable,
    /// It may change or leave in any minor, with an upgrade note.
    Experimental,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Experimental => "experimental",
        }
    }
}

/// That a name is going away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deprecation {
    /// The first release without it, as its tag: `cli/v2.0.0`.
    pub leaves: &'static str,
    /// The name to use instead, as the roster writes it.
    pub replacement: &'static str,
}

/// One exception to "stable, and staying".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
    pub kind: Kind,
    /// As `surface/roster.json` writes it: `catalog fetch`, `catalog fetch --root`,
    /// `vaults.*.url`, `YIDAM_ROOT`.
    pub name: &'static str,
    pub tier: Tier,
    pub deprecated: Option<Deprecation>,
}

/// Every name that is experimental or deprecated. An entry here needs its row under "Stability"
/// in `docs/cli-reference.md` and a regenerated roster; the gates name whichever is missing.
///
/// Which other names are experimental at 1.0 is an audit RFC-0099 leaves to its last step.
pub static SURFACES: &[Surface] = &[
    // Published to clients and not enforced.
    experimental(Kind::Oauth, "scopes_supported"),
    // Every key of a dispatch declaration, which no shipped example uses. A key added to the file
    // needs its own line: `tests/gates/surface_tiers.rs` fails without one.
    experimental(Kind::Dispatch, "config"),
    experimental(Kind::Dispatch, "model"),
    experimental(Kind::Dispatch, "pass_env"),
    experimental(Kind::Dispatch, "reads"),
    experimental(Kind::Dispatch, "run"),
    experimental(Kind::Dispatch, "version"),
];

const fn experimental(kind: Kind, name: &'static str) -> Surface {
    Surface {
        kind,
        name,
        tier: Tier::Experimental,
        deprecated: None,
    }
}

/// What a table says about one name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing<'t> {
    pub tier: Tier,
    pub deprecated: Option<&'t Deprecation>,
}

impl Surface {
    /// Whether this entry is about `name`: the name itself, or what it is part of.
    fn covers(&self, kind: Kind, name: &str) -> bool {
        let below: &[&str] = match (self.kind, kind) {
            (Kind::Command, Kind::Command | Kind::Flag) => &[" "],
            (own, asked) if own != asked => return false,
            (own, _) if own.is_key() => &[".", "[]"],
            _ => &[],
        };
        name.strip_prefix(self.name)
            .is_some_and(|rest| rest.is_empty() || below.iter().any(|b| rest.starts_with(b)))
    }

    /// The mark help prints, brackets included.
    fn mark(&self) -> String {
        Standing {
            tier: self.tier,
            deprecated: self.deprecated.as_ref(),
        }
        .mark()
        .unwrap_or_default()
    }

    /// The line a person sees on using this name, or `None` where it is not going away.
    fn notice(&self) -> Option<String> {
        let gone = self.deprecated?;
        Some(format!(
            "warning: the {} `{}` is deprecated and leaves in {}; use `{}`",
            self.kind.label(),
            self.name,
            gone.leaves,
            gone.replacement
        ))
    }
}

impl Standing<'_> {
    fn mark(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.tier == Tier::Experimental {
            parts.push(self.tier.as_str().to_string());
        }
        if let Some(gone) = self.deprecated {
            parts.push(format!(
                "deprecated, leaves in {}: use `{}`",
                gone.leaves, gone.replacement
            ));
        }
        (!parts.is_empty()).then(|| format!("[{}]", parts.join("; ")))
    }
}

/// The standing of one surface, given every name it goes by: an alias stands where the name it
/// is an alias of does.
///
/// A part of something experimental is experimental, whatever its own entry says. Of two
/// deprecations, the one closer to the name is its own.
pub fn standing<'t, S: AsRef<str>>(table: &'t [Surface], kind: Kind, names: &[S]) -> Standing<'t> {
    let mut covering: Vec<&Surface> = table
        .iter()
        .filter(|s| names.iter().any(|n| s.covers(kind, n.as_ref())))
        .collect();
    covering.sort_by_key(|s| s.name.len());
    let experimental = covering.iter().any(|s| s.tier == Tier::Experimental);
    Standing {
        tier: if experimental {
            Tier::Experimental
        } else {
            Tier::Stable
        },
        deprecated: covering.iter().rev().find_map(|s| s.deprecated.as_ref()),
    }
}

fn under(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path} {name}")
    }
}

/// `names` under each of `paths`, once each.
pub fn joined(paths: &[String], names: &[String]) -> Vec<String> {
    let all: BTreeSet<String> = paths
        .iter()
        .flat_map(|p| names.iter().map(|n| under(p, n)))
        .collect();
    all.into_iter().collect()
}

/// The name a flag goes by first: its long spelling, or its short one. None for a positional.
pub fn flag_name(arg: &Arg) -> Option<String> {
    arg.get_long()
        .map(|l| format!("--{l}"))
        .or_else(|| arg.get_short().map(|s| format!("-{s}")))
}

// ── help ──────────────────────────────────────────────────────────────────────

/// `command` with a mark in front of the description of everything `table` lists.
///
/// A command below a listed one carries the mark too, since its own help is a page of its own.
/// A flag below one does not, because the mark at the top of that page is about all of it.
pub fn mark(command: Command, table: &[Surface]) -> Command {
    if table.is_empty() {
        return command;
    }
    mark_below(command, "", table)
}

fn mark_below(command: Command, path: &str, table: &[Surface]) -> Command {
    let prefixed = |mark: &str, text: String| format!("{mark} {text}").trim_end().to_string();
    command
        .mut_args(|arg| {
            let name = flag_name(&arg).map(|n| under(path, &n));
            let Some(entry) = table
                .iter()
                .find(|s| s.kind == Kind::Flag && Some(s.name) == name.as_deref())
            else {
                return arg;
            };
            let mark = entry.mark();
            let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
            let long = arg.get_long_help().map(ToString::to_string);
            let arg = arg.help(prefixed(&mark, help));
            match long {
                Some(long) => arg.long_help(prefixed(&mark, long)),
                None => arg,
            }
        })
        .mut_subcommands(|sub| {
            let here = under(path, sub.get_name());
            let sub = match standing(table, Kind::Command, &[&here]).mark() {
                Some(mark) => {
                    let about = sub.get_about().map(ToString::to_string).unwrap_or_default();
                    let long = sub.get_long_about().map(ToString::to_string);
                    let sub = sub.about(prefixed(&mark, about));
                    match long {
                        Some(long) => sub.long_about(prefixed(&mark, long)),
                        None => sub,
                    }
                }
                None => sub,
            };
            mark_below(sub, &here, table)
        })
}

// ── use ───────────────────────────────────────────────────────────────────────

/// Every command and flag one invocation named, as typed and as declared.
///
/// clap reports the declared name whatever was typed, and a deprecated name is often an alias.
/// So clap says which arguments the command line set, and `argv` says how each was spelled.
fn invoked(tree: &Command, matches: &ArgMatches, argv: &[String]) -> Vec<(Kind, String)> {
    let mut out = Vec::new();
    let mut paths = vec![String::new()];
    let (mut command, mut matches, mut rest) = (tree, matches, argv);
    loop {
        let next = matches.subcommand().and_then(|(name, below)| {
            let sub = command.find_subcommand(name)?;
            let at = rest
                .iter()
                .position(|t| t == name || sub.get_all_aliases().any(|a| a == t))?;
            Some((sub, below, at))
        });
        let here = next.as_ref().map_or(rest, |(_, _, at)| &rest[..*at]);
        for arg in command.get_arguments() {
            let id = arg.get_id().as_str();
            let known = matches.try_contains_id(id).is_ok();
            if !known || matches.value_source(id) != Some(ValueSource::CommandLine) {
                continue;
            }
            let Some(declared) = flag_name(arg) else {
                continue;
            };
            let mut names = spellings(arg, here);
            names.push(declared);
            out.extend(joined(&paths, &names).into_iter().map(|n| (Kind::Flag, n)));
        }
        let Some((sub, below, at)) = next else {
            return out;
        };
        let names = [rest[at].clone(), sub.get_name().to_string()];
        paths = joined(&paths, &names);
        out.extend(paths.iter().map(|p| (Kind::Command, p.clone())));
        (command, matches, rest) = (sub, below, &rest[at + 1..]);
    }
}

/// Which of `arg`'s names appear among `tokens`, given that it was set there.
fn spellings(arg: &Arg, tokens: &[String]) -> Vec<String> {
    let tokens = || tokens.iter().take_while(|t| *t != "--");
    let long = arg
        .get_long()
        .into_iter()
        .chain(arg.get_all_aliases().into_iter().flatten())
        .map(|l| format!("--{l}"))
        .filter(|l| {
            tokens().any(|t| {
                t.strip_prefix(l.as_str())
                    .is_some_and(|r| r.is_empty() || r.starts_with('='))
            })
        });
    let short = arg
        .get_short()
        .into_iter()
        .chain(arg.get_all_short_aliases().into_iter().flatten())
        .filter(|s| tokens().any(|t| t.starts_with('-') && !t.starts_with("--") && t.contains(*s)))
        .map(|s| format!("-{s}"));
    long.chain(short).collect()
}

/// The deprecated entries of `table` that this invocation, or `env`, uses.
fn used<'t>(
    table: &'t [Surface],
    tree: &Command,
    matches: &ArgMatches,
    argv: &[String],
    env: &Env,
) -> Vec<&'t Surface> {
    let typed = invoked(tree, matches, argv);
    let set: Vec<&str> = env
        .names()
        .filter(|n| {
            // An empty variable is an unset one, here as everywhere (`env.rs`).
            let value = env.raw_named(n).map(|v| v.to_string_lossy());
            value.is_some_and(|v| !v.trim().is_empty())
        })
        .collect();
    table
        .iter()
        .filter(|s| s.deprecated.is_some())
        .filter(|s| match s.kind {
            Kind::Command | Kind::Flag => typed.iter().any(|(kind, name)| s.covers(*kind, name)),
            Kind::Environment => set.iter().any(|n| is_variable(s.name, n)),
            _ => false,
        })
        .collect()
}

/// Whether the variable `name` is the one the roster lists as `listed`, which may be a family:
/// `YIDAM_VAULT_<NAME>_ROLE_ARN`.
fn is_variable(listed: &str, name: &str) -> bool {
    match listed.split_once("<NAME>") {
        Some((before, after)) => {
            name.len() > before.len() + after.len()
                && name.starts_with(before)
                && name.ends_with(after)
        }
        None => listed == name,
    }
}

/// The deprecated entries of `table` whose key `file`, one of `kind`, sets.
fn configured<'t>(table: &'t [Surface], kind: Kind, file: &toml::Value) -> Vec<&'t Surface> {
    table
        .iter()
        .filter(|s| s.kind == kind && s.deprecated.is_some())
        .filter(|s| {
            let steps: Vec<&str> = s.name.split('.').collect();
            has(file, &steps)
        })
        .collect()
}

/// `text` as a table to look for keys in, or `None` where it is not one.
fn read(kind: Kind, text: &str) -> Option<toml::Value> {
    if kind.is_yaml() {
        shape(yidam_core::yaml::from_str(text).ok()?)
    } else {
        toml::from_str(text).ok()
    }
}

/// The keys of a YAML value. What a key holds is not kept, and one that holds nothing is not set.
fn shape(value: yidam_core::yaml::Value) -> Option<toml::Value> {
    use yidam_core::yaml::Value;
    Some(match value {
        Value::Null => return None,
        Value::Mapping(map) => {
            let named = |(key, value): (Value, Value)| Some((key.as_str()?.into(), shape(value)?));
            toml::Value::Table(map.into_iter().filter_map(named).collect())
        }
        Value::Sequence(items) => toml::Value::Array(items.into_iter().filter_map(shape).collect()),
        _ => toml::Value::Boolean(true),
    })
}

/// Whether a value stands at a roster path: `a.b`, with `*` for any key and `a[]` for any
/// element of `a`.
fn has(value: &toml::Value, steps: &[&str]) -> bool {
    let Some((step, below)) = steps.split_first() else {
        return true;
    };
    let key = step.trim_end_matches("[]");
    let depth = (step.len() - key.len()) / 2;
    let Some(table) = value.as_table() else {
        return false;
    };
    table
        .iter()
        .filter(|(k, _)| key == "*" || *k == key)
        .any(|(_, v)| in_elements(v, depth, below))
}

fn in_elements(value: &toml::Value, depth: usize, below: &[&str]) -> bool {
    if depth == 0 {
        return has(value, below);
    }
    value
        .as_array()
        .is_some_and(|items| items.iter().any(|v| in_elements(v, depth - 1, below)))
}

/// One line on stderr for each deprecated command, flag and variable this invocation uses.
pub fn warn(tree: &Command, matches: &ArgMatches, env: &Env) {
    if SURFACES.is_empty() {
        return;
    }
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    say(&used(SURFACES, tree, matches, &argv, env));
}

/// One line on stderr for each deprecated key a file of `kind` sets.
///
/// `text` is one that already parsed. A key is named once however many times a process reads
/// the file, in how many repositories, or at how many commits: `intersect diff` reads a binding
/// at two, and warns where either sets the key.
pub fn warn_keys(kind: Kind, text: &str) {
    #[cfg(test)]
    if heard::by_a_test(kind, text) {
        return;
    }
    if SURFACES.iter().any(|s| s.kind == kind) {
        if let Some(file) = read(kind, text) {
            say(&configured(SURFACES, kind, &file));
        }
    }
}

/// [`warn_keys`] over a table of a test's own, since [`SURFACES`] deprecates nothing. The lines
/// are kept where stderr would have had them.
#[cfg(test)]
pub(crate) mod heard {
    use super::{configured, read, unsaid, Kind, Said, Surface};
    use std::cell::RefCell;

    struct Ear {
        table: &'static [Surface],
        said: Said,
        lines: Vec<String>,
    }

    thread_local! {
        static EAR: RefCell<Option<Ear>> = const { RefCell::new(None) };
    }

    /// What `run` warns of on this thread, were `table` the one in force.
    pub(crate) fn during(table: &'static [Surface], run: impl FnOnce()) -> Vec<String> {
        let (said, lines) = (Said::new(), Vec::new());
        EAR.set(Some(Ear { table, said, lines }));
        run();
        EAR.take().map(|ear| ear.lines).unwrap_or_default()
    }

    pub(super) fn by_a_test(kind: Kind, text: &str) -> bool {
        EAR.with_borrow_mut(|ear| {
            let Some(ear) = ear else { return false };
            if let Some(file) = read(kind, text) {
                let found = configured(ear.table, kind, &file);
                ear.lines.extend(unsaid(&mut ear.said, &found));
            }
            true
        })
    }
}

/// What this process has already said, by kind and name: `catalog` is a command and a config key.
type Said = BTreeSet<(&'static str, &'static str)>;

fn say(surfaces: &[&'static Surface]) {
    static SAID: Mutex<Said> = Mutex::new(Said::new());
    let mut said = SAID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for line in unsaid(&mut said, surfaces) {
        eprintln!("{line}");
    }
}

/// The lines for the surfaces not yet in `said`, which then holds them.
fn unsaid(said: &mut Said, surfaces: &[&Surface]) -> Vec<String> {
    surfaces
        .iter()
        .filter(|s| said.insert((s.kind.section(), s.name)))
        .filter_map(|s| s.notice())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn entry(kind: Kind, name: &'static str, tier: Tier, gone: bool) -> Surface {
        let deprecated = if gone {
            Some(Deprecation {
                leaves: "cli/v2.0.0",
                replacement: "new",
            })
        } else {
            None
        };
        Surface {
            kind,
            name,
            tier,
            deprecated,
        }
    }

    const TABLE: &[Surface] = &[
        entry(Kind::Command, "lab", Tier::Experimental, false),
        entry(Kind::Command, "old", Tier::Stable, true),
        entry(Kind::Command, "keep was", Tier::Stable, true),
        entry(Kind::Flag, "keep now --gone", Tier::Stable, true),
        entry(Kind::Flag, "keep now --try", Tier::Experimental, false),
        entry(Kind::Flag, "keep now --former", Tier::Stable, true),
        entry(Kind::Flag, "keep now -z", Tier::Stable, true),
        entry(Kind::Config, "vaults.*.url", Tier::Stable, true),
        entry(Kind::Config, "due.dates[].key", Tier::Stable, true),
        entry(Kind::Config, "serve", Tier::Stable, true),
        entry(Kind::Binding, "layers[].name", Tier::Stable, true),
        entry(Kind::Collation, "seats", Tier::Stable, true),
        entry(Kind::Environment, "YIDAM_OLD", Tier::Stable, true),
        entry(Kind::Environment, "YIDAM_V_<NAME>_ARN", Tier::Stable, true),
    ];

    /// `old` and `lab` are commands. `keep now` was `keep was`, and its `--current` was
    /// `--former`.
    fn tree() -> Command {
        let flag = |name: &'static str| {
            Arg::new(name)
                .long(name)
                .action(clap::ArgAction::SetTrue)
                .help("Does it")
        };
        Command::new("yidam")
            .subcommand(Command::new("old").about("The old one").arg(flag("deep")))
            .subcommand(
                Command::new("lab")
                    .about("Trial")
                    .long_about("Trial, at length")
                    .subcommand(Command::new("mix").about("Mixes").arg(flag("deep"))),
            )
            .subcommand(
                Command::new("keep").about("Stays").subcommand(
                    Command::new("now")
                        .about("Is here")
                        .alias("was")
                        .arg(Arg::new("node"))
                        .arg(flag("gone").long_help("Does it, at length"))
                        .arg(flag("try"))
                        .arg(flag("current").alias("former"))
                        .arg(flag("zip").short('z'))
                        .arg(Arg::new("to").long("to").default_value("x")),
                ),
            )
    }

    fn names(argv: &[&str], env: &[(&str, &str)]) -> Vec<&'static str> {
        let full = std::iter::once("yidam").chain(argv.iter().copied());
        let matches = tree()
            .try_get_matches_from(full)
            .unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        let argv: Vec<String> = argv.iter().map(ToString::to_string).collect();
        used(TABLE, &tree(), &matches, &argv, &Env::of(env))
            .iter()
            .map(|s| s.name)
            .collect()
    }

    #[test]
    fn a_name_that_is_not_listed_is_stable_and_a_part_stands_with_its_whole() {
        let at = |kind, name: &str| standing(TABLE, kind, &[name]);
        for (kind, name) in [
            (Kind::Command, "keep"),
            (Kind::Command, "laboratory"),
            (Kind::Command, "older"),
            (Kind::Flag, "keep now --gone-too"),
            (Kind::Config, "server"),
            (Kind::Config, "lab"),
            (Kind::Binding, "serve"),
            (Kind::Config, "seats"),
        ] {
            let found = at(kind, name);
            assert_eq!(
                (found.tier, found.deprecated),
                (Tier::Stable, None),
                "{name}"
            );
        }
        for (kind, name) in [
            (Kind::Command, "lab"),
            (Kind::Command, "lab mix"),
            (Kind::Flag, "lab mix --deep"),
            (Kind::Flag, "keep now --try"),
        ] {
            assert_eq!(at(kind, name).tier, Tier::Experimental, "{name}");
        }
        for (kind, name) in [
            (Kind::Flag, "old --deep"),
            (Kind::Config, "serve.act"),
            (Kind::Collation, "seats[].corpus"),
            (Kind::Environment, "YIDAM_V_<NAME>_ARN"),
        ] {
            let found = at(kind, name);
            assert_eq!(found.tier, Tier::Stable, "{name}");
            assert!(found.deprecated.is_some(), "{name}");
        }
        // By its declared name, an alias stands where the command does.
        let alias = standing(TABLE, Kind::Command, &["trial", "lab"]);
        assert_eq!(alias.tier, Tier::Experimental);
    }

    #[test]
    fn a_part_of_an_experimental_command_cannot_be_stable_and_its_own_deprecation_wins() {
        let mut part = entry(Kind::Flag, "lab --x", Tier::Stable, true);
        part.deprecated = Some(Deprecation {
            leaves: "cli/v1.5.0",
            replacement: "nearer",
        });
        let table = [part, entry(Kind::Command, "lab", Tier::Experimental, true)];
        let found = standing(&table, Kind::Flag, &["lab --x"]);
        assert_eq!(found.tier, Tier::Experimental);
        assert_eq!(found.deprecated.map(|d| d.replacement), Some("nearer"));
    }

    /// Every help page a listed name is on carries its mark, and the order of a page is kept.
    #[test]
    fn help_marks_what_the_table_lists_and_nothing_else() {
        const GONE: &str = "[deprecated, leaves in cli/v2.0.0: use `new`]";
        let marked = mark(tree(), TABLE);
        let about: Vec<(String, String)> = marked
            .get_subcommands()
            .map(|c| (c.get_name().into(), c.get_about().unwrap().to_string()))
            .collect();
        let want = [
            ("old", format!("{GONE} The old one")),
            ("lab", "[experimental] Trial".to_string()),
            ("keep", "Stays".to_string()),
        ];
        assert_eq!(about, want.map(|(n, a)| (n.to_string(), a)));

        let page = |path: &[&str], flag: &str| {
            let argv = ["yidam"].iter().chain(path).chain([&flag]).copied();
            let shown = mark(tree(), TABLE).try_get_matches_from(argv.collect::<Vec<_>>());
            shown.expect_err("help is an early exit").to_string()
        };
        assert!(page(&["lab"], "--help").starts_with("[experimental] Trial, at length"));
        assert!(page(&["lab"], "--help").contains("[experimental] Mixes"));
        assert!(page(&["lab", "mix"], "-h").starts_with("[experimental] Mixes"));
        assert_eq!(
            page(&["lab", "mix"], "-h").matches('[').count(),
            2,
            "and `[OPTIONS]`"
        );
        let now = page(&["keep", "now"], "-h");
        assert!(now.starts_with("Is here"), "{now}");
        assert!(now.contains(&format!("{GONE} Does it")), "{now}");
        assert!(now.contains("[experimental] Does it"), "{now}");
        let long = page(&["keep", "now"], "--help");
        assert!(
            long.contains(&format!("{GONE} Does it, at length")),
            "{long}"
        );
    }

    #[test]
    fn a_table_with_nothing_in_it_leaves_every_help_page_alone() {
        let page = |c: Command| c.clone().render_long_help().to_string();
        assert_eq!(page(mark(tree(), &[])), page(tree()));
        // A table of keys has no place on one either.
        let key = [entry(Kind::Dispatch, "run", Tier::Experimental, false)];
        assert_eq!(page(mark(tree(), &key)), page(tree()));
    }

    #[test]
    fn using_a_deprecated_name_is_noticed_however_it_is_spelled() {
        for (argv, want) in [
            (&["old"][..], &["old"][..]),
            // Its flag goes with it: one line and not two.
            (&["old", "--deep"], &["old"]),
            (&["keep", "now"], &[]),
            (&["keep", "was"], &["keep was"]),
            (&["keep", "now", "--gone"], &["keep now --gone"]),
            (&["keep", "now", "--current"], &[]),
            (&["keep", "now", "--former"], &["keep now --former"]),
            (
                &["keep", "was", "--former"],
                &["keep was", "keep now --former"],
            ),
            (&["keep", "now", "--zip"], &[]),
            (&["keep", "now", "-z"], &["keep now -z"]),
            // A value is not a use, and neither is a default.
            (&["keep", "now", "--to=--gone"], &[]),
            (&["keep", "now", "--", "--gone"], &[]),
            (&["keep", "now", "was"], &[]),
            // Experimental is not deprecated.
            (&["lab", "mix"], &[]),
            (&["keep", "now", "--try"], &[]),
        ] {
            assert_eq!(names(argv, &[]), want, "{argv:?}");
        }
    }

    #[test]
    fn a_variable_is_used_when_it_is_set_and_not_empty() {
        for (env, want) in [
            (("YIDAM_OLD", "1"), &["YIDAM_OLD"][..]),
            (("YIDAM_OLD", " "), &[]),
            (("YIDAM_OLDER", "1"), &[]),
            (("YIDAM_V_COLD_ARN", "a"), &["YIDAM_V_<NAME>_ARN"]),
            (("YIDAM_V__ARN", "a"), &[]),
            (("YIDAM_V_ARN", "a"), &[]),
        ] {
            assert_eq!(names(&["keep"], &[env]), want, "{env:?}");
        }
    }

    #[test]
    fn a_config_key_is_used_where_the_file_sets_it() {
        for (text, want) in [
            ("[vaults.cold]\nurl = 'x'", &["vaults.*.url"][..]),
            ("[vaults.cold]\nregion = 'x'", &[]),
            (
                "[[due.dates]]\nclass = 'x'\n[[due.dates]]\nkey = 'y'",
                &["due.dates[].key"],
            ),
            ("[[due.dates]]\nclass = 'x'", &[]),
            ("[due]\ndates = 'x'", &[]),
            ("[serve]\nact = true", &["serve"]),
            ("", &[]),
        ] {
            let found = configured(TABLE, Kind::Config, &toml::from_str(text).unwrap());
            let found: Vec<&str> = found.iter().map(|s| s.name).collect();
            assert_eq!(found, want, "{text}");
        }
    }

    /// A key is used by the file it is a key of. Another kind's file may spell the same path.
    #[test]
    fn a_key_is_used_only_by_a_file_of_its_own_kind() {
        let file = "[[layers]]\nname = 'x'\n[[seats]]\ncorpus = 'y'".parse::<toml::Table>();
        let file = toml::Value::Table(file.unwrap());
        for (kind, want) in [
            (Kind::Binding, &["layers[].name"][..]),
            (Kind::Collation, &["seats"]),
            (Kind::Config, &[]),
        ] {
            let found: Vec<&str> = configured(TABLE, kind, &file)
                .iter()
                .map(|s| s.name)
                .collect();
            assert_eq!(found, want, "{kind:?}");
        }
    }

    #[test]
    fn a_name_is_said_once_as_each_thing_it_is() {
        let command = entry(Kind::Command, "catalog", Tier::Stable, true);
        let key = entry(Kind::Config, "catalog", Tier::Stable, true);
        let mut said = Said::new();
        assert_eq!(unsaid(&mut said, &[&command, &command]).len(), 1);
        let second = unsaid(&mut said, &[&command, &key]);
        assert!(
            matches!(&second[..], [one] if one.contains("the config key `catalog`")),
            "{second:?}"
        );
        assert!(unsaid(&mut said, &[&command, &key]).is_empty());
    }

    #[test]
    fn the_notice_is_one_line_with_the_release_and_the_replacement() {
        let line = |s: &Surface| s.notice();
        assert_eq!(
            line(&TABLE[3]).as_deref(),
            Some(
                "warning: the flag `keep now --gone` is deprecated and leaves in cli/v2.0.0; \
                 use `new`"
            )
        );
        assert_eq!(line(&TABLE[0]), None);
    }
}
