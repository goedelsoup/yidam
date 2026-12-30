use super::*;

/// Are the REGEN blocks current, and does a generator answer for each of them?
///
/// Borrows `regen --check`'s non-writing mode rather than reimplementing the generator
/// list. That is the whole reason [`crate::cmd::stale_blocks`] exists as a
/// function: a second list would be the third one that command was written to prevent.
/// [`crate::cmd::unclaimed_blocks`] is the other half and is borrowed for the same reason —
/// it reads the same `GENERATORS` list the gate does, so what `doctor` calls a generator and
/// what the gate calls one cannot drift.
///
/// It cannot borrow the *refusal*, though, and should not. `yidam regen` bails in a shallow clone
/// because a gate that cannot compute its verdict may not return one; `doctor` is the report the
/// person reaches for when something is refusing, so it answers instead — with the same cause and
/// the same remedy, at `warn`, because a depth-1 CI checkout is a normal thing to be in.
pub(super) fn check_regen(read: &crate::corpus::Corpus) -> Answer {
    let root = read.root();
    if crate::git::is_shallow(root) {
        return Answer::warn(
            "cannot be checked in a shallow clone: `genesis` reads the repository's first \
             commit, which a truncated history does not have",
            Some("git fetch --unshallow, or fetch-depth: 0 in CI"),
        );
    }
    // Both halves of the gate's question, or this report says a repository is fine while
    // `regen --check` fails it — which is the disagreement `stale_blocks` exists to avoid on
    // the other half.
    let unclaimed = match crate::cmd::unclaimed_blocks(root) {
        Ok(u) => u,
        Err(e) => return Answer::fail(format!("could not be computed: {e:#}"), None),
    };
    if !unclaimed.is_empty() {
        let names: Vec<String> = unclaimed
            .iter()
            .map(|u| format!("{} (yidam {})", u.file, u.generator))
            .collect();
        return Answer::fail(
            format!(
                "{} block(s) name a command no generator writes, so nothing writes them: {}",
                unclaimed.len(),
                names.join(", ")
            ),
            Some(
                "correct the command or delete the block — `yidam regen --check` lists the generators",
            ),
        );
    }
    match crate::cmd::stale_blocks_from(read, crate::regen::Carrier::Checked) {
        Err(e) => Answer::fail(format!("could not be computed: {e:#}"), None),
        Ok(stale) if stale.is_empty() => {
            Answer::ok("every REGEN block holds what its generator produces")
        }
        Ok(stale) => {
            let names: Vec<String> = stale
                .iter()
                .map(|s| format!("{} ({})", s.file, s.generator))
                .collect();
            Answer::fail(
                format!("{} block(s) stale: {}", stale.len(), names.join(", ")),
                Some("yidam regen, committed as a `regen:` commit"),
            )
        }
    }
}

/// The workflow genesis installs, relative to the repository root.
const CI: &str = ".github/workflows/ci.yml";

/// The working summary genesis installs, relative to the repository root.
const CLAUDE: &str = ".claude/CLAUDE.md";

/// Where Claude Code's files are.
const HARNESS_DIR: &str = ".claude";

/// The settings a new repository gets, which hold the loop's two hooks and nothing else.
const HOOKS_URL: &str =
    "https://github.com/goedelsoup/yidam/blob/main/sadhana/root/claude-settings.json";

/// The region tokens, as the scaffold and `yidam-vendor-update` spell them.
const CI_OPEN: &str = "<!-- YIDAM:CI -->";
const CI_CLOSE: &str = "<!-- /YIDAM:CI -->";
const CLAUDE_OPEN: &str = "<!-- YIDAM:CLAUDE -->";
const CLAUDE_CLOSE: &str = "<!-- /YIDAM:CLAUDE -->";

/// The template's `CLAUDE.md` headings, as every derivation made before the region existed
/// carries them.
///
/// The scaffold no longer writes them: its region is now one import of `AGENTS.md`. They stay
/// because they are what tells a template `CLAUDE.md` from an owner's in a repository that was
/// never marked, and those files do not change because the scaffold did.
const TEMPLATE_HEADINGS: &[&str] = &[
    "## The short version",
    "## Before writing",
    "## Before committing",
];

/// How to run a one-time migration this binary no longer carries (#3229).
fn last_carried(command: &str) -> String {
    let release = crate::cmd::migrate_lifts::LAST_WITH_THE_FIRST_EIGHT;
    format!("install {release} and run its `yidam migrate {command}`")
}

/// Whether a line is the marker `token`: after indentation and a YAML comment's `#`, it opens
/// with the token. The same rule `yidam-vendor-update`'s splice applies, so the two agree on
/// what a marker is.
fn marks(line: &str, token: &str) -> bool {
    line.trim_start_matches(|c: char| c.is_whitespace() || c == '#')
        .starts_with(token)
}

/// Whether `text` carries an opening and, after it, a closing marker.
fn has_region(text: &str, open: &str, close: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .position(|l| marks(l, open))
        .is_some_and(|i| lines[i + 1..].iter().any(|l| marks(l, close)))
}

/// Whether a `CLAUDE.md` carries any of the template's sections. One that does not is the
/// owner's, and is not asked for a region.
fn claude_is_template(text: &str) -> bool {
    text.lines()
        .any(|l| TEMPLATE_HEADINGS.contains(&l.trim_end()))
}

/// Whether `text` carries a `yidam routes` block the generator will find.
///
/// Read by the marker parser `regen` itself uses, and masked first for the reason
/// [`crate::regen::unclaimed_in`] gives: a document that *shows* the marker in a code fence
/// does not carry one.
fn has_routes_block(text: &str) -> bool {
    use yidam_core::markers::{parse_markers, Marker};
    parse_markers(&crate::markdown::mask_code(text))
        .into_iter()
        .any(|m| matches!(m, Marker::Regen { command, .. } if command == "yidam routes"))
}

/// Does `AGENTS.md` carry the reading routes a re-vendor updates? — #1135.
///
/// A separate question from [`check_regen`], which judges the blocks a file carries and so
/// cannot see one that is missing. A derivation made before RFC-0039 has no `yidam routes`
/// markers, `update_file_regen` writes nothing where it finds none, and `regen --check`
/// reports every block current. Of sixteen route lines the template added before the block
/// existed, two reached a derivation, and nothing reported the other fourteen (#969).
///
/// A `warn` and not a `fail`: the whole-file list still works, and it is what every
/// derivation had until this landed. No `AGENTS.md` skips rather than passes, for the reason
/// [`check_kuten_read`] gives: there is nothing to carry the block. Nothing vendored and no
/// task layer skips too — the `AGENTS.md` `yidam init` writes has no routes to carry (#2280).
pub(super) fn check_routes(root: &Path) -> Answer {
    let Ok(text) = std::fs::read_to_string(root.join("AGENTS.md")) else {
        return Answer::skipped("no `AGENTS.md`, so there is no reading list to route");
    };
    const HELD: &str = "`AGENTS.md` reads by occasion, from the vendored routes";
    if has_routes_block(&text) {
        return Answer::offers(HELD, vec![Offered::adopted("routes")]);
    }
    let run = last_carried("routes");
    let remedy = if root.join(super::super::routes::VENDORED).exists() {
        format!("{run}, committed as a `migrate:` commit")
    } else if root.join(TASK_LAYER).exists() {
        format!("mise run yidam-vendor-update, then {run}")
    } else {
        // Nothing vendored and no task to vendor with: a repository `yidam init` wrote, whose
        // `AGENTS.md` names the published prelude instead. A remedy naming a task it does not
        // have sends the reader nowhere (#2280).
        return Answer::skipped(
            "nothing is vendored here, so there are no routes for `AGENTS.md` to carry",
        );
    };
    Answer::offers(
        HELD,
        vec![Offered::open(
            "routes",
            "`AGENTS.md` has no `yidam routes` block, so no re-vendor reaches its reading list",
            remedy,
        )],
    )
}

/// Do `ci.yml` and `CLAUDE.md` mark the part a re-vendor updates? — #1054.
///
/// The question [`check_routes`] asks of `AGENTS.md`, asked of the other two files genesis
/// installs once. Without markers `yidam-vendor-update` reaches neither, so a gate added
/// upstream never reaches this repository's CI, and nothing else would say so.
///
/// The hooks half is asked wherever `.claude/` exists, so a repository whose `.claude/` holds
/// a `settings.json` and no `CLAUDE.md` gets the question too (#2232).
///
/// A `warn`, for the reason `routes` gives. A `CLAUDE.md` with none of the template's sections
/// is the owner's whole, and asks for no region: there is no part of it to mark, and a finding
/// nothing can resolve would be one to live with forever.
pub(super) fn check_scaffold(root: &Path) -> Answer {
    use super::super::migrate_scaffold as m;
    let ci = std::fs::read_to_string(root.join(CI)).ok();
    let claude = std::fs::read_to_string(root.join(CLAUDE)).ok();
    // The harness is present when its directory is: an agent that works here reads `.claude/`,
    // whether or not anyone wrote a `CLAUDE.md` into it (#2232).
    let harness = root.join(HARNESS_DIR).is_dir();
    if ci.is_none() && claude.is_none() && !harness {
        return Answer::skipped(format!(
            "no `{}` and no `{}`, so there is nothing a re-vendor could update",
            CI, CLAUDE
        ));
    }
    let mut unmarked = vec![];
    if ci
        .as_deref()
        .is_some_and(|t| !has_region(t, CI_OPEN, CI_CLOSE))
    {
        unmarked.push(CI);
    }
    if claude
        .as_deref()
        .is_some_and(|t| claude_is_template(t) && !has_region(t, CLAUDE_OPEN, CLAUDE_CLOSE))
    {
        unmarked.push(CLAUDE);
    }
    // Both offers are collected before either is judged, so a decline of the regions
    // cannot hide missing hooks (RFC-0066 §1).
    let regions = if unmarked.is_empty() {
        Offered::adopted("scaffold-regions")
    } else {
        Offered::open(
            "scaffold-regions",
            format!(
                "no YIDAM region in {}, so no re-vendor reaches the part that is yidam's",
                unmarked
                    .iter()
                    .map(|f| format!("`{f}`"))
                    .collect::<Vec<_>>()
                    .join(" or ")
            ),
            format!(
                "{}, then mise run yidam-vendor-update",
                last_carried("scaffold")
            ),
        )
    };
    let mut offers = vec![regions];
    // The hooks, asked of a repository the harness works in: one with a `.claude/` directory,
    // `CLAUDE.md` or none (#2232). Without them no session is handed where the loop stands, and
    // nothing else would say so (#1444).
    if harness {
        let installed = std::fs::read_to_string(root.join(m::SETTINGS))
            .is_ok_and(|t| m::settings_has_hooks(&t));
        offers.push(if installed {
            Offered::adopted("scaffold-hooks")
        } else {
            Offered::open(
                "scaffold-hooks",
                format!(
                    "`{}` does not run `yidam hook`, so no session is handed `cycle --brief`",
                    m::SETTINGS
                ),
                format!("add the two hooks of {HOOKS_URL} to `{}`", m::SETTINGS),
            )
        });
    }
    Answer::offers(
        "each file genesis installed marks the part a re-vendor updates, and the loop's \
         hooks are installed",
        offers,
    )
}

/// The commands that check a corpus. `yidam lint` counts unless it is one of the flags that
/// only prints or writes.
const CI_GATES: &[&str] = &["yidam graph-check", "yidam regen --check", "yidam lint"];

/// `yidam lint` flags that check nothing.
const NOT_A_GATE: &[&str] = &["--bless", "--explain", "--init-baseline"];

/// The inherited `mise.yidam.toml` tasks that run one of [`CI_GATES`]. A test reads each one's
/// `run` and holds it to that.
const GATE_TASKS: &[&str] = &[
    "graph-check",
    "graph-lint",
    "graph-lint-gate",
    "graph-lint-commits",
    "regen-check",
];

/// How many of the repository's own tasks deep a `mise run` is followed.
const TASK_DEPTH: usize = 3;

/// The corpus gates some shell text runs.
///
/// Comments are cut first, whole-line and trailing: the scaffold's workflow explains its gates
/// in comments, and a workflow whose every gate was deleted but whose prose still names them
/// must not pass. A `mise run` of an inherited gate task counts, addressed bare or as `//:`,
/// as does one of the repository's own tasks whose `run` reaches a gate: two of fifteen
/// derived workflows gate through `mise run ci` or `mise run //:graph-lint` and name no
/// `yidam` command at all.
fn gates_in(text: &str, own_task: &dyn Fn(&str) -> Option<String>, depth: usize) -> Vec<String> {
    gate_hits(text, own_task, depth)
        .into_iter()
        .map(|h| h.label)
        .collect()
}

/// One corpus gate some shell text runs, and whether it runs over the staged tree.
#[derive(Debug, PartialEq)]
struct GateHit {
    label: String,
    staged: bool,
}

/// [`gates_in`], keeping whether each gate carries `--staged` (RFC-0070 §5).
///
/// A gate counts as staged when its own command carries the flag. An inherited gate task
/// never does: its `run` is the working-tree command. One of the repository's own tasks
/// whose `run` reaches gates both ways is two hits, one of each.
fn gate_hits(text: &str, own_task: &dyn Fn(&str) -> Option<String>, depth: usize) -> Vec<GateHit> {
    let mut found: Vec<GateHit> = vec![];
    let mut add = |label: String, staged: bool| {
        if !found.iter().any(|h| h.label == label) {
            found.push(GateHit { label, staged });
        }
    };
    for line in text.lines() {
        let code = match line.find('#') {
            Some(i) if line[..i].trim().is_empty() => continue,
            Some(i) if line[..i].ends_with(char::is_whitespace) => &line[..i],
            _ => line,
        };
        for gate in CI_GATES {
            for (at, _) in code.match_indices(gate) {
                let rest = &code[at + gate.len()..];
                // A whole command, not a prefix of another: `yidam lint-x`.
                if rest.starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_') {
                    continue;
                }
                if *gate == "yidam lint"
                    && NOT_A_GATE.iter().any(|f| rest.trim_start().starts_with(f))
                {
                    continue;
                }
                let command: String = rest
                    .chars()
                    .take_while(|c| !matches!(c, ';' | '&' | '|'))
                    .collect();
                let staged = command.split_whitespace().any(|w| w == "--staged");
                let label = if staged {
                    format!("{gate} --staged")
                } else {
                    (*gate).to_string()
                };
                add(label, staged);
            }
        }
        // `private-paths` alone checks where files are and not the graph, so it is not one.
        for gates in crate::cmd::gates_run::called_in(code) {
            let corpus: Vec<&str> = gates
                .iter()
                .filter(|g| g.reads_the_corpus())
                .map(|g| g.name())
                .collect();
            if !corpus.is_empty() {
                add(format!("yidam gates run ({})", corpus.join(", ")), false);
            }
        }
        for (at, _) in code.match_indices("mise run ") {
            let token: String = code[at + "mise run ".len()..]
                .chars()
                .take_while(|c| {
                    !c.is_whitespace() && !matches!(c, '"' | '\'' | '`' | ';' | '&' | '|' | ')')
                })
                .collect();
            // `//:task` is the root's task; `//web:task` is a subproject's, and not inherited.
            let task = match token.strip_prefix("//:") {
                Some(t) => t,
                None if token.starts_with("//") => continue,
                None => token.as_str(),
            };
            if GATE_TASKS.contains(&task) {
                add(format!("mise run {token}"), false);
            } else if depth > 0 {
                if let Some(run) = own_task(task) {
                    let inner = gate_hits(&run, own_task, depth - 1);
                    for staged in [true, false] {
                        let these: Vec<&str> = inner
                            .iter()
                            .filter(|h| h.staged == staged)
                            .map(|h| h.label.as_str())
                            .collect();
                        if !these.is_empty() {
                            add(format!("mise run {token} ({})", these.join(", ")), staged);
                        }
                    }
                }
            }
        }
    }
    found
}

/// A task's `run`, from the repository's own `mise.toml`, as one piece of shell text.
fn own_task_run(mise: &toml::Value, task: &str) -> Option<String> {
    let run = mise.get("tasks")?.get(task)?.get("run")?;
    match run {
        toml::Value::String(s) => Some(s.clone()),
        toml::Value::Array(a) => Some(
            a.iter()
                .filter_map(toml::Value::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => None,
    }
}

/// Does this repository's CI run a corpus gate? — #1054.
///
/// A workflow that runs none leaves a green check saying nothing about the graph. #1054
/// reported one derivation in that state; it gated through `mise run //:graph-lint` and named
/// `yidam` only in a comment, which is why [`gates_in`] cuts comments and follows tasks.
/// Measured 2026-09-29, all fourteen derived workflows gate. Read offline from
/// `.github/workflows/`: this cannot see CI that lives anywhere else, so a `warn` and never a
/// `fail`, and the detail says what it looked at.
///
/// A local hook that runs a gate counts too (RFC-0070 §5). #1519's corpus gated every commit
/// from a pre-commit hook and was warned on every run. The detail names the hook and what it
/// does not reach, so a hook is not mistaken for CI.
pub(super) fn check_ci(root: &Path) -> Answer {
    let mise = std::fs::read_to_string(root.join("mise.toml"))
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok());
    let own_task = |task: &str| mise.as_ref().and_then(|m| own_task_run(m, task));
    let hooks = hook_gates(root, &own_task);
    let hook_text = hooks.held();

    let dir = root.join(".github/workflows");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        if let Some(text) = hook_text {
            return Answer::offers(text, vec![Offered::adopted("ci")]);
        }
        // Both warn arms are the one `ci` offer: a repository with no workflows here usually
        // runs CI where this cannot read, and a decline naming where answers both.
        return Answer::offers(
            "",
            vec![Offered::open(
                "ci",
                format!(
                    "no `.github/workflows/`, so no CI this can read checks the corpus{}",
                    hooks.note()
                ),
                "a CI step running `yidam gates run`, on whichever forge this repository is",
            )],
        );
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml" || x == "yaml"))
        .collect();
    files.sort();
    let mut gates: Vec<String> = vec![];
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        for g in gates_in(&text, &own_task, TASK_DEPTH) {
            if !gates.contains(&g) {
                gates.push(g);
            }
        }
    }
    if gates.is_empty() {
        if let Some(text) = hook_text {
            return Answer::offers(text, vec![Offered::adopted("ci")]);
        }
        return Answer::offers(
            "",
            vec![Offered::open(
                "ci",
                format!(
                    "none of {} workflow(s) runs a corpus gate, so a green check says nothing \
                     about the graph{}",
                    files.len(),
                    hooks.note()
                ),
                format!(
                    "add the lines `# {CI_OPEN}` and `# {CI_CLOSE}` at the end of `jobs:` in \
                     `{CI}`, then mise run yidam-vendor-update, which writes the gates between them"
                ),
            )],
        );
    }
    let mut held = format!("runs {}", gates.join(", "));
    if let Some(text) = hook_text {
        held.push_str("; ");
        held.push_str(&text);
    }
    Answer::offers(held, vec![Offered::adopted("ci")])
}

/// The hooks a commit or a push runs, of which only these can gate one.
const GATE_HOOKS: &[&str] = &["pre-commit", "pre-push"];

/// What the hooks git would run say about the corpus gates.
#[derive(Debug, Default)]
struct HookGates {
    /// Each hook that runs a gate, as it is named to the reader, with the gates it runs.
    gating: Vec<(String, Vec<String>)>,
    /// What every gating hook binds: this clone, or the checkouts that opt in.
    binds: &'static str,
    /// Gates a hook names that do not count, or count with a caveat, and why.
    notes: Vec<String>,
}

impl HookGates {
    /// The detail for a check held by these hooks, or `None` when none gates.
    fn held(&self) -> Option<String> {
        if self.gating.is_empty() {
            return None;
        }
        let each: Vec<String> = self
            .gating
            .iter()
            .map(|(hook, gates)| format!("runs {} in the hook at `{hook}`", gates.join(", ")))
            .collect();
        Some(format!(
            "{}, which binds only {}{}",
            each.join(" and "),
            self.binds,
            self.note()
        ))
    }

    /// Appended to the detail, so a person whose hook git skips, or whose gate does not count,
    /// is told why.
    fn note(&self) -> String {
        if self.notes.is_empty() {
            String::new()
        } else {
            format!("; {}", self.notes.join("; "))
        }
    }
}

/// Read the `pre-commit` and `pre-push` hooks git would run in `root` for corpus gates.
///
/// The directory is `git rev-parse --git-path hooks`, which follows `core.hooksPath`. Only
/// the two hook names are read, so a `.sample` file never is. A hook that is not executable
/// on a platform that checks the bit is not run by git and so gates nothing; it is named in
/// [`HookGates::skipped`] when it would otherwise have counted.
fn hook_gates(root: &Path, own_task: &dyn Fn(&str) -> Option<String>) -> HookGates {
    let Some(raw) = crate::git::Git::new(root)
        .args(["rev-parse", "--git-path", "hooks"])
        .try_run()
    else {
        return HookGates::default();
    };
    let dir = root.join(raw.trim());
    // The common directory, not this worktree's: a linked worktree runs the hooks under the
    // main repository's `.git/hooks`.
    let git_dir = crate::git::Git::new(root)
        .args(["rev-parse", "--git-common-dir"])
        .try_run()
        .map(|d| root.join(d.trim()));
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let local = git_dir.is_some_and(|g| canon(&dir).starts_with(canon(&g)));
    let mut out = HookGates {
        binds: if local {
            "this clone and its linked worktrees"
        } else {
            "the checkouts that set `core.hooksPath` to it"
        },
        ..HookGates::default()
    };
    for name in GATE_HOOKS {
        let path = dir.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let hits = gate_hits(&text, own_task, TASK_DEPTH);
        if hits.is_empty() {
            continue;
        }
        let shown = canon(&path)
            .strip_prefix(canon(root))
            .map_or_else(|_| path.display().to_string(), crate::paths::slash);
        let labels = |staged: Option<bool>| {
            hits.iter()
                .filter(|h| staged.is_none_or(|s| h.staged == s))
                .map(|h| h.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        if !runnable(&path) {
            out.notes.push(format!(
                "`{shown}` runs {} but is not executable, so git does not run it",
                labels(None)
            ));
            continue;
        }
        // A pre-commit gate without `--staged` checks the working tree, not the commit: the
        // defect RFC-0070 fixes, so it is not counted. A push has no staged tree, so a
        // pre-push gate counts as written, with what it reads named.
        let counted: Vec<String> = if *name == "pre-commit" {
            let unstaged = labels(Some(false));
            if !unstaged.is_empty() {
                out.notes.push(format!(
                    "`{shown}` runs {unstaged} without `--staged`, so it checks the working \
                     tree, not the commit"
                ));
            }
            hits.iter()
                .filter(|h| h.staged)
                .map(|h| h.label.clone())
                .collect()
        } else {
            out.notes.push(format!(
                "`{shown}` reads the working tree, which can hold edits the pushed commits do \
                 not"
            ));
            hits.iter().map(|h| h.label.clone()).collect()
        };
        if !counted.is_empty() {
            out.gating.push((shown, counted));
        }
    }
    out
}

/// Would git run this hook? On unix, only if it is executable.
fn runnable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::git::fixture::git;
    use tempfile::TempDir;

    /// The tree `yidam init` leaves: an `AGENTS.md`, no vendored routes and no task layer.
    /// Warning there would name `mise run yidam-vendor-update`, which it cannot run (#2280).
    #[test]
    fn routes_skips_an_agents_file_with_nothing_vendored() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join("AGENTS.md"), "# Agents\n").unwrap();
        assert_eq!(check_routes(tmp.path()).verdict, Verdict::Skipped);
        std::fs::write(tmp.path().join(TASK_LAYER), "").unwrap();
        let a = check_routes(tmp.path());
        assert_eq!(a.verdict, Verdict::Warn, "{}", a.detail);
    }

    fn no_tasks(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn a_gate_named_only_in_a_comment_is_not_run() {
        let text = "\
# yidam graph-check, from column 0
jobs:
  corpus:
    # runs `yidam graph-check` and `mise run graph-lint`
    steps:
      - run: echo ok # then yidam regen --check
      - run: yidam lint --bless
      - run: yidam lint-report
      - run: mise run //web:graph-check
";
        assert_eq!(gates_in(text, &no_tasks, TASK_DEPTH), Vec::<String>::new());
    }

    #[test]
    fn a_gate_is_found_run_directly_or_through_an_inherited_task() {
        let text = "\
      - run: yidam lint --commits --range origin/main..HEAD
      - run: yidam regen --check
      - run: mise run //:graph-lint
      - run: \"mise run regen-check\"
";
        assert_eq!(
            gates_in(text, &no_tasks, TASK_DEPTH),
            [
                "yidam lint",
                "yidam regen --check",
                "mise run //:graph-lint",
                "mise run regen-check"
            ]
        );
    }

    /// ohio-budget's workflow runs `mise run ci`, and its own `[tasks.ci]` runs the gate.
    #[test]
    fn a_repository_task_is_followed_to_the_gate_it_runs() {
        let mise: toml::Value = toml::from_str(
            "[tasks.ci]\nrun = [\"cargo test\", \"mise run check\"]\n\
             [tasks.check]\nrun = \"yidam graph-check\"\n\
             [tasks.loop]\nrun = \"mise run loop\"\n\
             [tasks.web]\nrun = \"pnpm test\"\n",
        )
        .unwrap();
        let own = |t: &str| own_task_run(&mise, t);
        assert_eq!(
            gates_in("- run: mise run ci", &own, TASK_DEPTH),
            ["mise run ci (mise run check (yidam graph-check))"]
        );
        // A task that runs itself ends at the depth limit, and one that gates nothing is not a gate.
        assert!(gates_in("- run: mise run loop && mise run web", &own, TASK_DEPTH).is_empty());
        // The depth is a limit: a gate one task down is not seen with none to spend.
        assert!(gates_in("- run: mise run check", &own, 0).is_empty());
    }

    /// Every inherited task [`GATE_TASKS`] counts runs a gate, read from the task layer itself.
    /// A task renamed or re-pointed there would otherwise pass every workflow that calls it.
    #[test]
    fn every_gate_task_runs_a_gate_in_the_task_layer() {
        let text = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../mise.yidam.toml"),
        )
        .expect("mise.yidam.toml");
        let layer: toml::Value = toml::from_str(&text).expect("mise.yidam.toml parses");
        for task in GATE_TASKS {
            let run = layer
                .get(task)
                .and_then(|t| t.get("run"))
                .and_then(toml::Value::as_str)
                .unwrap_or_else(|| panic!("mise.yidam.toml has no `[{task}]` with a `run`"));
            assert!(
                !gates_in(run, &no_tasks, 0).is_empty(),
                "`[{task}]` runs `{run}`, which is no corpus gate"
            );
        }
    }

    /// The scaffold's own workflow passes, and every gate it runs is one this reads: a gate
    /// added to its region under a new command would otherwise reach every derivation and be
    /// invisible here.
    #[test]
    fn the_scaffold_s_gates_are_the_ones_this_reads() {
        let ci = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../sadhana/github/workflows/ci.yml"),
        )
        .expect("the scaffold workflow");
        let region = ci
            .split("<!-- YIDAM:CI -->")
            .nth(1)
            .and_then(|r| r.split("<!-- /YIDAM:CI -->").next())
            .expect("the scaffold's YIDAM:CI region");
        assert_eq!(
            gates_in(region, &no_tasks, TASK_DEPTH),
            [
                "yidam gates run (graph-check)",
                "yidam gates run (lint)",
                "yidam gates run (regen)"
            ]
        );
    }

    /// The whole list in one call, and the one gate that says nothing about the graph (#2542).
    #[test]
    fn the_shared_command_is_a_gate_unless_it_runs_only_private_paths() {
        assert_eq!(
            gates_in("- run: yidam gates run --private", &no_tasks, TASK_DEPTH),
            ["yidam gates run (graph-check, lint, regen)"]
        );
        for text in ["- run: yidam gates run private-paths", "- run: yidam gates"] {
            assert!(gates_in(text, &no_tasks, TASK_DEPTH).is_empty(), "{text}");
        }
    }

    /// A derived repository under git whose `core.hooksPath` hook holds `body`.
    fn hooked(body: &str, executable: bool) -> TempDir {
        let tmp = derived_repo();
        crate::git::fixture::init(tmp.path());
        git(tmp.path(), &["config", "core.hooksPath", ".githooks"]);
        let hook = tmp.path().join(".githooks/pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if executable { 0o755 } else { 0o644 };
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        #[cfg(not(unix))]
        let _ = executable;
        tmp
    }

    const STAGED_HOOK: &str = "#!/bin/sh\nset -e\nyidam lint --staged\n";

    /// #1519's corpus: no workflow, and every commit gated by a hook. A pass, naming the hook
    /// and what it does not reach.
    #[test]
    fn a_hook_that_runs_a_gate_passes_ci_and_is_named() {
        let tmp = hooked(STAGED_HOOK, true);
        let a = check_ci(tmp.path());
        assert_eq!(a.verdict, Verdict::Ok, "{}", a.detail);
        assert!(
            a.detail
                .contains("runs yidam lint --staged in the hook at `.githooks/pre-commit`"),
            "{}",
            a.detail
        );
        assert!(
            a.detail
                .contains("binds only the checkouts that set `core.hooksPath`"),
            "{}",
            a.detail
        );
    }

    /// A hook under `.git/hooks` binds this clone and its linked worktrees.
    #[test]
    fn a_pre_push_hook_in_the_git_dir_counts_as_written_and_binds_this_clone() {
        let tmp = derived_repo();
        crate::git::fixture::init(tmp.path());
        let hook = tmp.path().join(".git/hooks/pre-push");
        // `git init` writes `.git/hooks` only from a template, and a template can be empty.
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "yidam graph-check\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let a = check_ci(tmp.path());
        assert_eq!(a.verdict, Verdict::Ok, "{}", a.detail);
        assert!(
            a.detail
                .contains("runs yidam graph-check in the hook at `.git/hooks/pre-push`"),
            "{}",
            a.detail
        );
        assert!(
            a.detail
                .contains("binds only this clone and its linked worktrees"),
            "{}",
            a.detail
        );
        assert!(
            a.detail.contains(
                "`.git/hooks/pre-push` reads the working tree, which can hold edits the pushed \
                 commits do not"
            ),
            "{}",
            a.detail
        );
    }

    /// A pre-commit hook running a gate as written checks the working tree, the defect
    /// RFC-0070 fixes, so it does not count, and the detail names the missing flag.
    #[test]
    fn a_pre_commit_gate_without_staged_does_not_pass_ci() {
        let tmp = hooked("#!/bin/sh\nyidam lint\n", true);
        let a = check_ci(tmp.path());
        assert_eq!(a.verdict, Verdict::Warn, "{}", a.detail);
        assert!(
            a.detail.contains(
                "`.githooks/pre-commit` runs yidam lint without `--staged`, so it checks the \
                 working tree, not the commit"
            ),
            "{}",
            a.detail
        );
    }

    /// The same through `mise run`: the task's own command must carry the flag, and an
    /// inherited gate task never does.
    #[test]
    fn a_pre_commit_gate_through_a_task_needs_staged_in_the_task() {
        let tmp = hooked("#!/bin/sh\nmise run check\nmise run graph-lint\n", true);
        std::fs::write(
            tmp.path().join("mise.toml"),
            "[tasks.check]\nrun = \"yidam lint\"\n",
        )
        .unwrap();
        let a = check_ci(tmp.path());
        assert_eq!(a.verdict, Verdict::Warn, "{}", a.detail);
        assert!(
            a.detail.contains(
                "runs mise run check (yidam lint), mise run graph-lint without `--staged`"
            ),
            "{}",
            a.detail
        );
        std::fs::write(
            tmp.path().join("mise.toml"),
            "[tasks.check]\nrun = \"yidam lint --staged\"\n",
        )
        .unwrap();
        let a = check_ci(tmp.path());
        assert_eq!(a.verdict, Verdict::Ok, "{}", a.detail);
        assert!(
            a.detail
                .contains("runs mise run check (yidam lint --staged) in the hook at"),
            "{}",
            a.detail
        );
    }

    /// `git init` writes `pre-commit.sample`, which git never runs.
    #[test]
    fn a_sample_hook_does_not_pass_ci() {
        let tmp = derived_repo();
        crate::git::fixture::init(tmp.path());
        let hooks = tmp.path().join(".git/hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::write(hooks.join("pre-commit.sample"), STAGED_HOOK).unwrap();
        assert_eq!(check_ci(tmp.path()).verdict, Verdict::Warn);
    }

    /// A hook git would not run gates nothing, and the warning says why it did not count.
    #[cfg(unix)]
    #[test]
    fn a_hook_that_is_not_executable_does_not_pass_ci() {
        let tmp = hooked(STAGED_HOOK, false);
        let a = check_ci(tmp.path());
        assert_eq!(a.verdict, Verdict::Warn, "{}", a.detail);
        assert!(
            a.detail.contains(
                "`.githooks/pre-commit` runs yidam lint --staged but is not executable, so git does not \
                 run it"
            ),
            "{}",
            a.detail
        );
    }

    /// A workflow gate still holds the check, and a hook gate is named beside it.
    #[test]
    fn a_workflow_gate_passes_with_the_hook_beside_it() {
        let tmp = hooked(STAGED_HOOK, true);
        let workflows = tmp.path().join(".github/workflows");
        std::fs::create_dir_all(&workflows).unwrap();
        std::fs::write(workflows.join("ci.yml"), "- run: yidam graph-check\n").unwrap();
        let a = check_ci(tmp.path());
        assert_eq!(a.verdict, Verdict::Ok, "{}", a.detail);
        assert!(
            a.detail
                .starts_with("runs yidam graph-check; runs yidam lint --staged in the hook at"),
            "{}",
            a.detail
        );
    }
}

#[cfg(test)]
mod region_tests {
    use super::*;

    fn scaffold(rel: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(rel),
        )
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    #[test]
    fn the_scaffold_carries_both_regions_in_the_spelling_this_reads() {
        assert!(has_region(
            &scaffold("sadhana/github/workflows/ci.yml"),
            CI_OPEN,
            CI_CLOSE
        ));
        assert!(has_region(
            &scaffold("sadhana/root/CLAUDE.md"),
            CLAUDE_OPEN,
            CLAUDE_CLOSE
        ));
    }

    /// The region a re-vendor writes is the import of `AGENTS.md`, so a derivation keeps one
    /// working contract and `CLAUDE.md` cannot drift from it.
    #[test]
    fn the_scaffold_claude_region_imports_agents_md() {
        let text = scaffold("sadhana/root/CLAUDE.md");
        let open = text.find(CLAUDE_OPEN).unwrap();
        let close = text.find(CLAUDE_CLOSE).unwrap();
        let region = &text[open..close];
        assert!(
            region.lines().any(|l| l.trim() == "@../AGENTS.md"),
            "the scaffold's CLAUDE.md region does not import AGENTS.md:\n{region}"
        );
        assert!(
            !TEMPLATE_HEADINGS.iter().any(|h| region.contains(h)),
            "the scaffold's CLAUDE.md region carries a section of its own again:\n{region}"
        );
    }

    /// The headings name something real: the template `CLAUDE.md` an unmigrated derivation
    /// still has, kept as a fixture because the scaffold stopped writing it.
    #[test]
    fn the_template_headings_are_the_pre_region_template_s() {
        let text = scaffold("yidam/cli/tests/fixtures/scaffold/claude-before-regions.md");
        let at: Vec<usize> = TEMPLATE_HEADINGS
            .iter()
            .map(|h| {
                text.find(h)
                    .unwrap_or_else(|| panic!("the pre-region template has no `{h}`"))
            })
            .collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
        assert!(claude_is_template(&text));
        assert!(!has_region(&text, CLAUDE_OPEN, CLAUDE_CLOSE));
    }

    /// `yidam-vendor-update` stays quiet about a `CLAUDE.md` with none of these headings, by a
    /// regex of its own. A heading here and not there asks an owner for a region that
    /// the task does not miss, or the other way round.
    #[test]
    fn the_re_vendor_reads_the_same_template_headings() {
        let task = scaffold("mise.yidam.toml");
        let line = task
            .lines()
            .find(|l| l.starts_with("splice_region .claude/CLAUDE.md"))
            .expect("the task splices CLAUDE.md");
        let alternation = line
            .split_once("'^## (")
            .and_then(|(_, r)| r.split_once(')'))
            .map(|(a, _)| a)
            .unwrap_or_else(|| panic!("no heading alternation in: {line}"));
        let theirs: Vec<String> = alternation.split('|').map(|h| format!("## {h}")).collect();
        assert_eq!(theirs, TEMPLATE_HEADINGS);
    }

    #[test]
    fn a_marker_in_a_yaml_comment_or_on_its_own_line_is_the_same_marker() {
        assert!(marks("  # <!-- YIDAM:CI --> trailing words", CI_OPEN));
        assert!(marks("<!-- /YIDAM:CLAUDE -->", CLAUDE_CLOSE));
        assert!(!marks("  # see <!-- YIDAM:CI --> above", CI_OPEN));
        assert!(!has_region(
            "<!-- /YIDAM:CI -->\n<!-- YIDAM:CI -->\n",
            CI_OPEN,
            CI_CLOSE
        ));
    }

    /// A block shown in a code fence is not one the file carries.
    #[test]
    fn a_routes_block_is_one_the_generator_would_write_into() {
        let block = "<!-- REGEN: yidam routes\n-->\nx\n<!-- /REGEN -->\n";
        assert!(has_routes_block(block));
        assert!(!has_routes_block(&format!("```\n{block}```\n")));
        assert!(!has_routes_block(
            &block.replace("yidam routes", "yidam status")
        ));
        assert!(has_routes_block(&scaffold("sadhana/root/AGENTS.md")));
    }
}
