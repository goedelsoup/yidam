# Test Harness

How the yidam template is tested and how regressions are detected across model versions.

This document describes yidam's own test infrastructure. It is **not** prelude — derived
repositories do not inherit it and the bootstrap agent does not read it. It lives beside the
harness it describes.

## Status

**Experimental, not a gate** (#946, decided 2026-11-04). The results hold one scenario
(`causal-inference`), one model and one run, from 2026-08-21. A regression detector with one
datapoint cannot detect a regression. CI runs the harness crate's own unit tests only; the
model evaluation never runs there. There is also no domain owner agent yet (step 3 below), so
Q1 cannot be measured. Treat a result here as a sample, not as evidence the bootstrap is
unchanged. The harness becomes a gate when it runs on a schedule over more than one scenario.

**The run of 2026-08-21 is not comparable with a run made after #3031.** That agent worked in a
tree that held `docs/`, `examples/`, `.github/` and the rest of what `yidam clone` withholds.
`docs/quality-rubric.md` is a copy of the rubric, so the tree held the criteria it was scored by.
A run made now is given none of that. A difference between the two may be the model, or may be
what the agent could read, and nothing in either snapshot says which. `harness diff` does not
refuse the pair: both are at protocol 0.6.0, and the protocol version covers the checks and the
rubric, not what the worktree holds. Record a new baseline before reading any comparison. That
is a paid run, and nobody has made it yet.

Four more scenario scripts once sat in `yidam/tests/fixtures/` (`manufacturing-technology`,
`ohio-geology`, `ohio-statutory-law`, `watershed-management`), each a `SCRIPT.md` and a
`GOAL.md`. They were input for the domain owner step, which was never built, and nothing read
them. They were removed in #1668. They remain in git history at commit `cae3be7a` for whoever
builds that step.

Everything in `yidam/tests/` is held out from the worktree the bootstrap agent runs in, and
`the_scoring_layer_does_not_reach_the_worktree` asserts it over the real tree. So is every
top-level path `yidam clone` does not copy (#3031). The harness reads the list `clone` reads,
`INHERITED` in `yidam/cli/src/cmd/payload.rs`, and keeps none of its own.
`no_file_in_the_worktree_states_the_rubric` then reads every file the agent is given and fails
on one that states a criterion, under any name. A rule about directories missed
`docs/quality-rubric.md` for as long as it was the only rule. That sentence
above was true only as an intention until protocol 0.2.0: `prepare_worktree` copied the whole
template, so the agent under evaluation ran in a directory holding the rubric, the judge's
criteria, and its scenario's `good_bootstrap_looks_like` — the reference description of a
good result for the domain it was about to be asked about. `judge.md` was worse than
available: it sat in `yidam/prelude/skills/`, the one directory a derived repo vendors, and
step 1 of the bootstrap skill told the agent to read it "so the genesis commit passes".

The quality bar the agent legitimately needs is in the skill's own steps and in the conduct
guidelines. The bands, the criteria and the reference descriptions are the instrument, and an
instrument the subject can read measures the reading.

## Design

Three agents participate in every test run:

| Agent | Role | Model |
|---|---|---|
| **Bootstrap** | The thing under test — runs the bootstrap skill against the scenario | Varies (the matrix dimension) |
| **Domain owner** | Simulates a human answering the bootstrap's ontology questions | Fixed (Haiku — cheap, credible) |
| **Judge** | Reads the resulting repo state and scores it against the rubric | Fixed (Opus — stable scorer) |

The domain owner is seeded with a [scenario](scenarios/) — sparse structured input
describing the domain well enough to answer questions believably, but not so fully specified
that it bypasses the bootstrap's interrogation loop. The [harness-side schema](harness/SCENARIO.md)
specifies what `scenario::load()` parses and how each field drives agent behavior.
`harness scenarios` loads every scenario file without calling a model, and the harness tests
assert the same, so a malformed scenario is found before anyone pays for a run.

## Execution

1. The Rust harness CLI copies the files `yidam clone` copies into a temporary directory, less
   `yidam/tests/` and symlinks, and makes a new git repository there
2. The bootstrap agent is invoked in that worktree with `BOOTSTRAP.md` as its entry prompt
3. The bootstrap's interrogation turns are routed to the domain owner agent
4. When the bootstrap commits, the harness captures the resulting repo state
5. Structural checks run against the state (automated, in Rust)
6. The judge agent scores quality against the [rubric](rubric.md)
7. A result snapshot is written to `tests/results/<scenario>/<model>/<date>/`

`harness run` writes the snapshot to the directory `--output` names. It creates a missing
directory and refuses one that is not empty, before it calls a model. Files left by an earlier
run would otherwise be scored with the new one, and a committed baseline is a result directory
too, so the harness does not clear it.

Step 3 is design, not implementation. There is no domain owner agent — the scenario is
inlined into the bootstrap's prompt — so the bootstrap has nobody to interrogate.

Everything else runs. The transcript is captured to `transcript.jsonl`; the run record beside
the result carries the runner, requested model, available metrics and permission denials; and
step 6 scores the result against the Q criteria, writing a band and its evidence per criterion
to `quality.json`. Scoring is opt-in — it is a second model call — and `harness judge`
re-scores a captured result without paying for the bootstrap again.

**Q1 is the exception, and it follows from step 3.** An agent told that no domain owner is
present has nobody to ask, so the judge is shown that fact and told not to read the absence of
clarifying turns as a property of the model. Q1 becomes a real measurement when a responder
exists.

### Choosing a bootstrap runner

From the template root, with the harness binary on PATH, run either command manually.
The second example also pays for a Claude judge call.

```sh
harness run --scenario yidam/tests/scenarios/causal-inference.md --output "$HOME/yidam-results/claude-run"
harness run --runner codex --model gpt-6-luna --judge \
  --scenario yidam/tests/scenarios/causal-inference.md --output "$HOME/yidam-results/codex-run"
```

`--runner` defaults to `claude` with model `claude-sonnet-4-6`. Codex requires an explicit
`--model`. The name never selects the CLI. Both receive the same stdin prompt. Both instruction
files remain in the tree, so Codex also reads `AGENTS.md` and Claude Code reads
`.claude/CLAUDE.md`. The tools and permission policies differ too. `diff` warns across runners.
Scoring a Codex run needs both programs on PATH. The judge still uses `claude --print`
and defaults to `claude-opus-5`.

### Codex permissions and sign-in

Tested on macOS with `codex-cli 0.180.0-alpha.5.1`. The built-in
[workspace-write policy](https://developers.openai.com/codex/permissions) protects Git
metadata. That can leave a complete tree with no genesis commit. The harness supplies a
[named profile](harness/yidam-harness/src/codex.toml) with minimal system reads, Apple's
command line tools and selector, and the Homebrew bin directory and Cellar entries for
mise and yidam. The shell can write to the disposable workspace (including `.git`) and a
private scratch directory. It has no network or approval escalation. Creating `.agents`
was refused and `.codex` stays protected. No full-access fallback is attempted.

Shared `/tmp` is denied. The harness sets `TMPDIR`, zsh's `TMPPREFIX` and the XDG state
and cache paths in private scratch space. This supports zsh here-documents. On macOS,
plain `mktemp` can still choose the protected system temp directory. An explicit template
such as `mktemp "$TMPDIR/tmp.XXXXXX"` works. Keep results outside the sandbox's readable
roots. Before any model call the harness checks that the shell cannot read or write probe
files in `/tmp` and the result directory, that a here-document works and that `git`,
`mise` and `yidam` start. It stops on failure. To repeat the macOS test, including a
real Git commit, without signing in or calling a model, run this outside a nested sandbox.

```sh
cargo test --manifest-path yidam/tests/harness/Cargo.toml -p yidam-harness \
  --lib real_profile_isolates_files_and_allows_commits -- --ignored
```

**Treat step 8.5 as deferred on Codex.** The installed CLI can run early checks.
The disposable home has no cached release and `mise run yidam-build` cannot download the
repository's pinned binary offline. The bootstrap skill instructs the agent to report the
deferral and skip the gate. Generated blocks can therefore remain stale and lint findings
can survive. A Claude run able to install its pin has an advantage on those outcomes.
Do not attribute that difference to model quality.

The Unix runner needs a file login at `$CODEX_HOME/auth.json` (default
`~/.codex/auth.json`). It clears the inherited environment except for PATH and points HOME
and CODEX_HOME at a fresh temporary directory containing the profile and a symlink to that
login. It checks that a sandboxed shell cannot open either path before starting `exec`.
Login refresh was not tested. If Codex replaces the symlink, the refreshed file disappears
when the harness removes the temporary home. Personal config, MCP definitions,
instructions and memory files stay outside the temporary home. The session is ephemeral,
with apps, plugins, memory reads, subagents and web search disabled. The executable search
path, installed tools, machine policies and account-side settings remain host-dependent.
Only the macOS sandbox has been exercised. The Claude runner and judge keep their usual setup.

### Reading the record

Protocol 0.5.0 adds runner identity and optional CLI version and token usage. Older records
default to Claude. Token counts retain provider semantics. Codex includes cached reads in
input, while Claude counts them separately. This Codex stream reports no resolved model,
price, duration or comparable assistant-turn count. A shell command can write before the
first file-change event. Those metrics stay unknown. A Codex run with no resolved model
needs [explicit owner acceptance](#accepting-a-requested-codex-model) before it can serve
as a baseline. Keep raw transcripts out of git.

A refused command can appear as `Command denied by sandbox` inside a failed command even
when the turn succeeds. The harness records evidence of blocked writes, commits and
required tools in `permission_denials` and warns the reader and judge. It records incidental
refusals, such as a failed directory listing or a cache warning on a successful command,
in `other_denials`. This distinction uses command text and status and can misclassify
compound commands. A refused patch can leave only an opaque tool call and the agent's
report of rejection. Detection in that case depends on the wording and can miss an
unreported refusal. Inspect the stream before attributing missing files to the model.
A Codex stream ending without `turn.completed` or `turn.failed` is interrupted. The harness
saves the partial capture and exits unsuccessfully without scoring it. When the snapshot
is missing or unreadable, `harness judge` recognizes the runner from transcript events and
refuses an interrupted Codex stream.

## Regression detection

A regression is any of:
- A structural check that previously passed now fails
- A judge quality score that drops by ≥1 band from the prior snapshot
- A new orphan node, missing genesis commit, or missing edge that wasn't present before

The first two are implemented — a band that drops between two scored snapshots is reported
with the rationale the judge gave for it. Comparison is refused across bootstrap protocol
versions
(see [VERSIONING.md](../../VERSIONING.md), Layer 3) rather than reported as a change in the
model. A comparison that *is* made says what it looked at, because "no regressions" reads the
same whether every band agreed or the quality half was never in play.

**The refusal is right, and it is also how this gate goes quiet.** After a protocol bump every
fresh run stamps the new version, so every `diff` against a baseline recorded under the old
one takes the refusal branch: the whole regression comparison is unavailable and nothing goes
red, because a refusal reads like a considered answer. That is the state protocol 0.3.0 → 0.4.0
left this in. `every_baseline_is_comparable_under_the_current_protocol` now fails while any
committed baseline is behind `PROTOCOL_VERSION`, so the inertness has to be dealt with rather
than noticed.

## The committed baseline

[`tests/results/`](results/) holds captured runs. Each is a real bootstrap — the corpus the
agent produced, the history it wrote, the verdicts the checks returned, and the judge's bands
with the evidence behind them.

A baseline is a golden fixture, and the fixture is the corpus. It never changes again, so a
recomputed verdict that differs from the recorded one means the checks moved, not the model.
`no_baseline_has_drifted` asserts that on every run of the harness tests, and
`harness check --verify` reports the same comparison for a person. Neither needs a model or an
API key: the expensive half of an eval is producing the run, and a committed baseline has
already paid for it.

The gate asks whether the verdicts still match, not whether they all pass. A baseline records
what a run produced, failures included — and a check that starts *passing* is drift too. What
is not committed is the raw event stream: everything read from it is parsed once into
`structural.json`, and the stream is a couple of megabytes of mostly this repository's own
prelude echoed back through tool results.

The one baseline here, `causal-inference` on 2026-08-21, was run in a worktree that held the
rubric. [Status](#status) says what that means for a comparison.

Re-recording is a judgement, not a refresh. A baseline updated without a stated reason is a
baseline that follows the code rather than holding it to anything.

### Accepting a requested Codex model

Use the resolved model whenever the runner reports it. Claude must report one, including
for older records whose runner defaults to Claude. If Codex leaves `model_resolved` null,
the baseline gate requires a successful turn, an explicit model request, the Codex CLI
version and a decision by the repository owner. A denied, interrupted or failed run
cannot qualify. A structural check failure is still a valid observation.

After reviewing the capture, the owner can record why it is useful despite the uncertainty.
Run this on a current-protocol result, substituting the owner's name and reason.

```sh
harness accept-requested-model --result "$HOME/yidam-results/codex-run" \
  --owner "<owner>" --reason "<why this comparison is useful despite the unknown model>"
```

The command makes no model call. It writes `requested_model_acceptance` to
`structural.json` and leaves `run.model_resolved` null. The gate matches the decision
to the requested name, CLI version and session ID when present. The owner name is a
declaration reviewed in git. The CLI does not authenticate it. The command refuses
to overwrite an existing decision. Neither re-scoring nor `rebaseline` grants acceptance,
and both preserve a recorded decision.

Even after acceptance, `harness diff` warns for each side with an unverified model
identity. A provider can change the model behind an alias between two requests. The
warning leaves the regression verdict unchanged.

### Carrying a baseline across a protocol bump

Re-running the scenario is the thorough answer to a bump and costs a bootstrap plus a judge
call. `harness rebaseline --result <dir> --reason <why>` is the answer for the case where the
recorded verdicts are demonstrably already what the new protocol produces. It needs no model,
and it refuses unless both hold:

1. The checks recomputed under the new protocol return exactly the recorded verdicts. The
   corpus never changes, so this says the S-half of the snapshot is already the new
   protocol's.
2. The recorded bands are the criteria `rubric.md` states now. Adding a Q criterion — which
   0.2.0 → 0.3.0 did — leaves a snapshot one band short of the instrument, and comparing those
   would report an absence as a result. Re-score with `harness judge` instead; it reads the
   captured result and needs no bootstrap re-run.

Neither is sufficient, which is why `--reason` is required rather than optional. Identical
verdicts on *this* corpus do not prove the checks are the same function: a check that got
**stricter** can agree on a baseline that passes under both and still turn a candidate's
honest pass into a fail — a moved check reported as a regression, exactly what the refusal
exists to prevent. A check that got **wider** cannot. Deciding which happened means reading a
diff, and the argument is written into the snapshot as `revalidated.reason`, beside the
verdicts it licensed, rather than into a commit message the next reader will not find.

## Cargo workspace

The harness lives in `tests/harness/` with its own `Cargo.toml` workspace root, independent
from the `crates/` template layer that derived repos inherit. See [directory conventions](../prelude/guidelines/directories.md).
