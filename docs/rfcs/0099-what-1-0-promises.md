# RFC-0099 — What 1.0 promises: fourteen decisions about tiers, versions and contracts

- **Status:** Accepted
- **Track:** I82
- **Amended 2026-12-25 (#2771):** D1, D2, D5 and D12 carry amendments where what has merged, or
  what the owner has since decided, differs from the text. Each note sits under the text it
  amends.
- **Relates to:**
  - RFC-0001 (the report contract). D7 settles the `exit.toml` it names and D8 the text it
    calls a byte-for-byte contract.
  - RFC-0005 (the MCP tool contract). D4, D13 and D14 say what its version means and what its
    digest covers.
  - RFC-0029 (the write tier). Its §2.5 orders who claims a contract version. D4 says what the
    number means, and changes nothing in §2.5.
  - RFC-0016 (the editor surface). `format_version` is its contract, and D2 and D3 add rows to
    its bump table.
  - RFC-0065 (the pin's `template` and `release` fields). D5 gives `release` a second reader
    and D6 retires `template`.
- **Versioning layers touched:**
  - **The bump.** None. This RFC ships nothing. Each decision is built in its own pull request.
  - **When built.** Every layer in [`VERSIONING.md`](../../VERSIONING.md) gains or loses text.
    Each decision below names its own bump.
- **Milestone:** `cli/v0.37.0`
- **Downstream reference case:** none. The evidence is this repository's own release history.

## Summary

The CLI is at `cli/v0.36.0`. Before a `cli/v1.0.0` can be cut, someone has to say what that
number promises. Fourteen issues each ask one part of that question, and each offers shapes
and a way to decline.

This RFC recommends one answer to each. Each decision is a section that stands alone. §4
lists the places where two answers must agree.

**Decided 2026-12-24.** The owner was asked each of the fourteen, with the recommendation and
its alternatives as the options. Thirteen were accepted as recommended. D12 was not: the
owner chose the release ref over the decline, and D12 below is written for that choice. Each
section ends with its decision and with what is still open. Nothing is built yet.

The recommendations share one position. **A 1.0 promises names and shapes: a command, a flag,
a report field, a check id, a config key, a tool. It does not promise how strict a gate is,
what the terminal prints, or the Rust crate.** Each promise gets a gate that reads the last
release, because a gate that reads only the current commit passes whenever two files change
together.

### The fourteen decisions

| | Issue | Recommendation | Cost | After 1.0 |
|---|---|---|---|---|
| D1 | #2536 | Two tiers, `stable` and `experimental`, and a `deprecated` marker that names a release. Unlisted means `stable`. | One table, three renderers, one gate | **One-way.** A stable surface cannot be made experimental in a minor, so the audit comes first |
| D2 | #2589 | One generated roster of names, compared to the last release. A name that left needs a ledger line. | One file, one ledger, one gate | Reversible. It must ship one release before 1.0 to be live at 1.0 |
| D3 | #2590 | Decline, made exact. Gate strictness is outside semver, because the pin holds the check set. An upgrade note names every new error. A set may grow in a minor. | Three table rows, one gate clause | **One-way.** The promise can be tightened later and never loosened |
| D4 | #2591 | The MCP contract is named in `VERSIONING.md` with a three-row bump table. It reaches 1.0.0 in the release that makes the CLI 1.0.0. | One section, one gate | The table is reversible. The 1.0.0 is not |
| D5 | #2592 | No new key. The pin's `release` is the marker. A binary older than the pin says so on an unknown key. The upgrade floor stays `cli/v0.15.0`. | One function, one test | **Must ship in 1.0.** A released binary cannot be taught later |
| D6 | #2593 | Fold the template into the CLI train. No new `v*` tags, the old ones stay, and `template` leaves the pin. | Medium: release script, pin writer, two documents | Reversible, and cheaper before 1.0 |
| D7 | #2596 | Split the codes. 0 passed, 1 a gate ran and failed, 2 the command could not run. | Small in code, an audit in docs and tests | **One-way** |
| D8 | #2597 | The issue's own rule. Text is for a person and may change in any release. `--format json` is the contract. | Two sentences | Reversible toward a promise only |
| D9 | #2598 | `bundle_version` gets a reader that refuses. Both unread `VERSION` files are deleted. | Small | The reader **must ship in 1.0** |
| D10 | #2599 | Decline. `yidam-core` stays at 0.x and outside the promise. It may not reach 1.0 without `#[non_exhaustive]`. | One paragraph | Reversible, which is the reason |
| D11 | #2600 | Keep a corpus with content as a release wrote it. Every later build loads it and finds at least what was found. | One fixture, one test | Reversible |
| D12 | #2602 | The marketplace entry points at a ref that the release moves, so the plugin a user installs is the one the last release shipped. | One manifest edit, one release step, two gates | Reversible |
| D13 | #2603 | A transport section in the contract document, under the same digest and version. | One contract minor | Reversible until contract 1.0.0 |
| D14 | #2604 | Resource URI templates and the five methods enter the contract. Prompt names stay outside it. | One contract minor | Names can be frozen later and never unfrozen |

## Problem

The issues were written at `cli/v0.34.0`. Every figure below was read again at `8d9204b8`,
which is `cli/v0.36.0`, on 2026-12-24. No binary was built for this RFC. A claim that needs a
run of the current binary is listed as not checked.

### What still holds

| Issue | Read at `cli/v0.36.0` |
|---|---|
| #2536 | The word `deprecated` appears under `yidam/cli/src` only in `outbound.rs`, about another crate's item. No command carries a tier. |
| #2589 | `FORMAT_VERSION` is `"1"`. `"reconciled"` is in `report.schema.json` at `cli/v0.31.0` and absent from `cli/v0.32.0` on. |
| #2590 | `LintConfig` has one key, `escalate_after`. |
| #2591 | `VERSIONING.md` mentions MCP only for the `.mcpb` bundle. |
| #2592 | `config.rs` has 26 `deny_unknown_fields`. No config, node or class type carries a version. |
| #2593 | `cli/v0.35.0` and `cli/v0.36.0` share their commits with `v0.25.0` and `v0.26.0`. No `v1` tag exists. |
| #2596 | No `exit.toml` is tracked. `main` exits 1 for every error and 2 for a usage error. |
| #2597 | `docs/cli-reference.md` still says text "is byte-stable". |
| #2598 | `yidam/sdks/parity/VERSION` reads `0.33.0` and `yidam/domains/parity/VERSION` reads `0.1.0`. The issue's search finds no reader for either. |
| #2599 | `yidam/sdks/rust/src` declares 39 public types and marks none `#[non_exhaustive]`. |
| #2600 | `upgrade-from-v0.15.0` is the only fixture tied to a release. Its recipe commits it "empty of domain". |
| #2602 | `marketplace.json` names `./yidam/plugin` and no ref. |
| #2603 | `tools.json` names neither probe route and none of the three body refusals. |
| #2604 | `tools.json` has no `prompts` key. Its digest covers that one file. |

### What moved, and what was found

- **The contract ledger** holds 69 versions and ends at 0.64.0. The issue read 67 and 0.62.0.
- **`checks.json`** holds 126 ids. The issue read 121. It records an id and a rationale and
  no severity, so it cannot yet show a severity that rose. D2 adds the column.
- **`yidam-core`** is 0.25.0, and the CLI depends on it by `{ path, version }`.
- **The plugin's skills.** `plugin_skills.rs` holds thirteen `include_str!`, not twelve.
- **No template tag was ever cut alone.** All 28 `v0.*` tags sit on a commit that also
  carries a `cli/v*` tag. #2593 checked four and left the rest open.
- **The contract already promises something by major.** `tools.json` says of a refusal code:
  "A code is never removed or reworded under the same contract major". No document says
  what a contract major is. That is #2591, shown from inside the contract.
- **A binary already names itself when it is too old.** On an unknown subcommand or argument,
  `main` prints which binary answered, because "the answer is often a binary older than the
command". D12 keeps this as the answer for a binary older than the last release.
- **The template parses one line of text.** A task in `mise.yidam.toml` reads `yidam --version`
  with `sed`. D8 keeps that one line stable.
- **`plugin_version.rs` already reads the last release.** It compares the plugin's files to
  the last `cli/v*` tag through git. D2 uses the same reach, so its gate is not a new kind.
- **`reconciled` was announced before it left.** An upgrade note under `cli/v0.27.0` says the
  report "keeps `reconciled`, always empty. The next release removes the command." The note
  under `cli/v0.32.0` records that the field is gone.

### Not checked

- The count of commands. The issues say about 80, and no binary was built to recount.
- Whether anything outside this repository depends on `yidam-core`, reads a `VERSION` file,
  or parses text output.
- Whether `marketplace.json` can point a subdirectory plugin at a moving ref. The first draft
  left this open. It was read from the documentation on 2026-12-24, and it can. D12 quotes it.

## Proposal

Each decision has the same parts: what is recommended, why, what it touches, what gate
holds it, which of the issue's open questions it answers, what the owner decided, and what
is still open. D12 is laid out differently, because its recommendation was not the one taken.

### 1. The two that come first

#### D1. Tiers and deprecation (#2536)

**Recommend.** Two tiers, `stable` and `experimental`, and one marker, `deprecated`, that
carries the release the surface leaves in and the name of its replacement. All three are
declared in one table beside the commands. A surface the table does not list is `stable`.

**Why.** A table of exceptions is the cheapest form. About 80 commands need no annotation,
and a reviewer reads every exclusion in one file. Clap metadata would put the tier on each
command, where a flag, a config key and an environment variable have no clap entry to carry
one. The one deprecation this project has run was three environment variables, so the marker
has to reach past commands. Declining freezes every surface at 1.0. That is coherent, and it
makes the first experiment after 1.0 a major release.

The semver table then binds `stable` only. The rules are:

| Surface | May change in a minor | May leave |
|---|---|---|
| `stable` | by addition only | at a major, after one release that shipped it `deprecated` |
| `experimental` | in any way, with an upgrade note | in any minor, with an upgrade note |

A report field gets no tier. A report from an experimental command is experimental whole. A
field of a stable command's report is stable, and D2 holds it.

> **Amended 2026-12-25 (#2759): a report field has the tier of the command that emits it.** This
> replaces "A report field gets no tier". The tier table still has no entry for a field. The roster
> takes each field's tier from the commands `report.schema.json` lists for it under `x-commands`:
>
> - A field at the top of a report has one entry for each command that emits it, with that
>   command's tier.
> - A path below a field is `experimental` only where every listed command that emits the field is.
>   One stable command keeps it stable, so an experimental command's report is not always
>   experimental whole.
> - The envelope is always `stable`. A field has no `deprecated` of its own, since it goes when its
>   command does.
>
> A command whose report the schema does not declare is not listed, so it holds no path
> ([#2747](https://github.com/goedelsoup/yidam/issues/2747)).

> **Amended 2026-12-25 (#2789): a path below a field has its own command too.** This replaces the
> second point above, by the owner's decision to "key nested paths by command". The roster lists
> `graph: nodes[].label` once for each command that prints it, with that command's tier. So an
> experimental command's report is experimental whole, apart from the envelope. A stable command's
> path stays held when another command prints the same one.

**Touches.** One table, of a kind, a name, a tier and an optional deprecation. `--help` marks
a listed command, `--help-all` groups by tier, and using a deprecated surface prints one line
on stderr. `docs/cli-reference.md` marks the same names. One paragraph goes into Layer 4 of
`VERSIONING.md`. One pull request, CLI minor.

**Gate.** Three assertions in one test. The reference page and the table name the same
surfaces. Every entry names a surface that exists. A deprecated entry whose release is the
manifest's version or older fails while the surface is still there.

**Answers.**

- Where the tier lives: in a table beside the commands.
- Whether two tiers are enough: yes.
- Whether the MCP contract belongs here: no. It has its own version, and D4 gives it a rule.
- How long a window is: one release as `deprecated`, and the removal waits for a major.

**Decided 2026-12-24.** Accepted as recommended: "Two tiers, major to remove". The window is one release as
`deprecated`, and the removal waits for a major. A window measured in months was declined.

**Still open.**

- Which surfaces are `experimental` at 1.0. The owner was not asked. This audit cannot follow
  1.0, because a stable surface cannot be demoted in a minor.

#### D2. Comparing each surface to the last release (#2589)

**Recommend.** One generated roster file with a section per surface, committed as a golden.
One gate reads the same file at the last `cli/v*` tag. A name present there and absent here
fails unless a removals ledger names it, with the release and the reason.

The roster covers command names, flags, report schema paths with their enum values, check ids
with their severities, config keys and environment variable names. Each entry carries its
tier from D1.

> **Amended 2026-12-25 (#2764, #2767): which files' keys are config keys.** "Config keys" means the
> keys of `.yidam/config.toml`, and of a binding or a collation under `.yidam/intersections/`.
> The roster has a section for each: `config`, `binding` and `collation`. A file's keys have a tier
> only where the file has a section on the roster. The [CLI reference](../cli-reference.md) says
> which files have none. Further kinds of file are the subject of
> [#2765](https://github.com/goedelsoup/yidam/issues/2765).

**Why.** The contract ledger works because it reads history. Every other golden regenerates,
so it passes when a field and its golden leave together. One roster with sections is one file
to review and one gate to keep. One ledger per surface would be six files with one rule.
Declining leaves removals to review, which is how `reconciled` left under `format_version`
"1".

D1 decides which rule a removal meets:

| The name that left was | Before 1.0 | From 1.0 |
|---|---|---|
| `stable` | a ledger line | a ledger line, a higher major than the last release, and `deprecated` in that release's roster |
| `experimental` | a ledger line | a ledger line |

> **Amended 2026-12-25 (#2756): the second column reads "After `cli/v1.0.0`".** This is the owner's
> decision: a stable name that was never deprecated may leave in `cli/v1.0.0` itself, with a ledger
> line, because no release before it promised to keep one. So the first column covers every release
> up to and including `cli/v1.0.0`, and the second binds a release whose predecessor is 1.0.0 or
> later. "From 1.0" under **Answers** below, and D1's table of what a stable name may do, read the
> same way.
>
> **Decided 2026-12-25.** Asked whether dropping a report field in `cli/v1.0.0` should still need a
> `format_version` bump, the owner answered: "No bump needed". The paragraph below says
> `VERSIONING.md` binds the removed-field row "from `cli/v1.0.0`". It binds the releases after it
> (#2756), so `cli/v1.0.0` may drop a report field with a ledger line.

**`reconciled` is recorded as an exception, and `format_version` stays "1".** It is the first
line of the ledger. A bump to "2" now would make every consumer degrade loudly over a field
that left four releases ago, and whose end an upgrade note had announced. `VERSIONING.md` then says
that the removal row binds from `cli/v1.0.0`.

**Touches.** A roster golden, written by the binary. A removals ledger. One gate, beside
`plugin_version.rs`, which already reads the last release through git. One pull request, with
no bump, since it ships no behaviour.

**Gate.** The gate itself. It is inert until one release carries the roster, so it has to
land at least one release before 1.0.

**Answers.**

- One ledger or many: one roster with sections, and one removals ledger.
- Whether a removal needs a major or a deprecation: both, for a stable name, from 1.0.
- Whether `format_version` goes to "2": no. The removal is recorded where the rule is written.

**Decided 2026-12-24.** Accepted as recommended: "One roster + ledger". `reconciled` is the first ledger line and
`format_version` stays "1". Cargo feature names and mise task names stay out of the roster.

**Still open.** Nothing.

### 2. Versioning rules

#### D3. A new error check, and a new value in a set (#2590)

**Recommend.** The issue's third answer, made exact. How strict a gate is sits outside
semver. A minor may add a check at error severity and may raise a severity. A patch may do
neither. Every such change is named in an upgrade note. A value set a report publishes may
grow in a minor, and a consumer treats a value it does not know as unknown.

**Why.** The second answer already exists. A derived repository pins a release, and its CI
runs that binary. A corpus meets a new check only when its owner moves the pin, with the
upgrade note in hand. So the pin is the check set, and nothing new has to be built for it.

The first answer, warning first and error at the next major, costs a major for every finding
worth failing on. A linter that learns a defect and may not report it until 2.0 is doing less
than its job. Counting a new enum value as a major fails the same way. `proposals[].verb`
gained `revise` in one release, and the `due` clocks went from nine to ten.

This is a one-way choice. A promise that gates do not tighten can be added in a later minor.
It can never be withdrawn in one.

**Touches.** Three rows in `VERSIONING.md`: a new check, a changed severity, a new value in a
set. One sentence in `report.schema.json`'s description, saying that every enum may grow. One
pull request, documentation and one clause.

**Gate.** A clause on D2's gate. A check id that is new at error severity, or whose severity
rose since the last release, must be named in a staged upgrade note. A removed enum value is
a removed roster name, which D2 already refuses. `fleet-check` stays the release-time check
on changed verdicts.

**Answers.**

- Whether the rule differs for `lint`, `doctor` and `graph-check`: no.
- Whether a raised severity is the same event as a new error check: yes.

**Decided 2026-12-24.** Accepted as recommended: "Outside semver". No config key holds a new check at warning. The
pin is the hold.

**Still open.** Nothing.

#### D4. The MCP contract's version (#2591)

**Recommend.** `VERSIONING.md` names the contract in a section of its own. It is a versioned
contract carried by the CLI, as `format_version` is, and it has no tag series. Its bump table
has three rows. It becomes 1.0.0 in the release that makes the CLI 1.0.0.

| Bump | What changed |
|---|---|
| Patch | Prose only. No name, argument, key, code or route moved |
| Minor | An addition: a tool, an optional argument, a result key, a refusal code, a route |
| Major | A call that worked now fails, or a result a client would mis-read |

Below 1.0.0 the minor stays the breaking position, as the parity README says today.

**Why.** A CLI 1.0 that serves a 0.x contract promises an MCP client nothing, and `serve` is
a stable command. After 1.0.0 the two versions move apart again. A contract major is a
breaking change to `serve`, so it needs a CLI major. A CLI major needs no contract major.
Declining keeps the rule in the parity README, and that file still has to say what a major
is, because the contract already cites one.

**Touches.** One section in `VERSIONING.md` and its reader's page. Two sentences in the
parity README's "Bumping the contract". One gate. One pull request, with no contract bump,
since `tools.json` does not change.

**Gate.** A structural comparison of `tools.json` with its copy at the last `cli/v*` tag. It
reads tool names, each tool's tier, required and declared arguments, the `required` keys of
each `outputSchema`, refusal codes and profile tool names. Something gone, or newly required,
needs a higher minor below 1.0.0 and a higher major from it. The digest ledger stays as it
is. It says a document changed, and this says which kind of change it was.

> **Amended 2026-12-29 (#2736): the gate reads what a schema allows, and `capabilities`.** This is
> the owner's decision. It also reads each `type` and `enum`, the result keys that `required` does
> not list, `additionalProperties` on an argument, and the keys of `capabilities`. An argument that
> allows less is a break, and so is a result that allows more. A refusal added for a call that used
> to work is not in the document, so whoever makes the bump places it.

**Answers.**

- Whether the contract reaches 1.0 with the CLI: yes, in the same release.
- Whether tier and profile membership are versioned: yes. A tool that moves tier can turn a
  working call into a refusal.

**Decided 2026-12-24.** Accepted as recommended: "Named layer, 1.0.0 with CLI".

**Still open.**

- Whether a contract major may ever ship inside a CLI minor, for a tier marked experimental.
  The owner was not asked.

#### D5. A corpus written for a later binary (#2592)

**Recommend.** No new key. The pin's `release` field in `.yidam.toml` is the marker. When a
file is refused for an unknown key and the pin names a release newer than the running binary,
the error says so in one line and names the release to install. `doctor` reports the same
comparison. The upgrade floor for 1.x stays `cli/v0.15.0`.

> **Amended 2026-12-25 (#2763, #2766): an unknown word gets the line too, in more files.** This
> replaces "refused for an unknown key", and the list of readers under **Touches**. The line
> answers for an unknown key or table, and for an unknown word of a closed set. The files are
> `.yidam/config.toml` (a pinned path dependency's too), `.yidam/tonpa.toml`, a role's `role.toml`
> and fixtures, and a binding or a collation. `doctor`'s `config` row gives it as well.
>
> A wrong type, a missing table and broken TOML keep the plain error. So do the words the binary
> refuses by a rule of its own, a role parameter's `type` and `[serve] act`. One case reads as
> unknown though it may not be: any refusal in `except` under `[[due.coverage]]`, whose error
> names no key.
>
> Over MCP, the `cycle` and `propose` tools repeat the whole cause of a refused config, so their
> message carries the line. The refusal codes do not change. No MCP tool reads a binding or a
> collation.

> **Amended 2026-12-28 (#2749): every strict reader of an authored file gives the line.** This
> replaces the list of files in the note above. The line also answers for a refused key in:
>
> - `.yidam/capabilities.toml`, with the two refusals of a `run` table that the binary words
>   itself, and a gather.
> - A seat's dispatch declaration, against the pin at the seat's own tip.
> - `authorship.yml`, a warehouse feed, `corpus.toml`, `interval:` in a class file, and
>   `refusals:` in `universal.yml`.
> - A source pack. A vendored pack, a kuten profile's `policy:` and `routes.yml` too: a re-vendor
>   writes them from the release the pin names.
> - The `serve --oauth` file, against the served corpus's pin. The file is the deployment's, and
>   that pin names the release the deployment should run.
>
> **An installed dependency gets a different line.** Its copy carries no pin. The host's pin names
> what the host installs, so comparing with it would send a reader to a release that may not help.
> The refusal says that the copy records no release and that the binary cannot tell. It names
> nothing to install. #3039 is for a copy that records one.
>
> The records the CLI writes keep the plain error, as an example's `history.toml` does.

**Why.** A format number needs a rule for when it moves. Every config key an older binary
would refuse is such a move, so the number would track the CLI's minor. The pin already
records that. A second number beside it is the kind of version #2598 found three of. The
decline shape, an error that names the release a key arrived in, needs a table of every key's
first release, kept by hand for good.

The reader has to ship in 1.0. A binary already released cannot be taught to look.

The floor is `cli/v0.15.0` because `upgrade_journey` already walks a repository from there
through every migration. Raising it drops code that works.

**Touches.** One function that the strict readers of `.yidam/config.toml`, the dependency
manifest and `role.toml` call on an unknown key. One `doctor` row. Two sentences in
`VERSIONING.md` on the floor. One pull request, CLI minor.

**Gate.** One test. It takes a fixture, moves its pin one release ahead, adds an unknown key,
and asserts the one line. D11's fixture serves.

**Answers.**

- Which marker: the pin's `release`.
- Whether one marker is enough: yes, where there is a pin.
- Whether a 1.x binary upgrades a `cli/v0.15.0` repository directly: yes. The floor may rise
  at a major and not in between.

**Decided 2026-12-24.** Accepted as recommended: "Use the pin's release". A dedicated key was declined.

**Still open.**

- A corpus with no `.yidam.toml`, or one whose pin reads `unreleased`, gets today's error.
  Whether that case earns a key of its own was not asked.
- A repository that authors with a newer binary than its pin has a pin that understates. No
  gate catches that today.

#### D6. The template's tag series (#2593)

**Recommend.** Fold Layer 1 into the CLI train. A normative change to the prelude takes the
CLI bump its row names. No new `v*` tag is cut. The 28 that exist stay, because pins resolve
against them. The pin writer stops emitting `template`, and a reader still tolerates it.

**Why.** All 28 template tags sit on CLI release commits. Two numbers have described one
event every time. At 1.0 the choices are one promise, or a `cli/v1.0.0` beside a `v0.27.0`
that nobody can explain. Giving `template` a reader would have a `doctor` check compare two
values cut from one commit. Declining costs one sentence and leaves the field unread, which
the issue's own done-when rules out.

The template's three rows move into the CLI's table. A new prelude document or skill is a
minor. A layout change, a REGEN marker change or a constitutional revision is a major.

**Touches.** `release.sh`, the pin writer in `provenance.rs`, the `template_pin` and
`versioning_layers` gates, and Layer 1 in both versioning documents. Medium, and one pull
request. RFC-0065 gets an amendment, since it specified the field.

**Gate.** `versioning_layers` already holds the documents to the tag prefixes the workflows
use, and it follows the change. One assertion is added: a written pin has no `template` key.

**Answers.**

- Whether a template-only release was ever needed: no, by the tag history.
- What happens to the tags already cut: they stay and resolve.

**Decided 2026-12-24.** Accepted as recommended: "Fold into the CLI train". A second series was declined, so a
prelude erratum takes a CLI patch.

**Still open.** Nothing.

#### D9. Three versions nothing reads (#2598)

**Recommend.** The bundle reader refuses a `bundle_version` it does not know, and names the
value it reads. `yidam/sdks/parity/VERSION` and `yidam/domains/parity/VERSION` are deleted.

**Why.** `bundle_version` is the one of the three with a consumer on the other side of a
release. A 1.0 reader that ignores it cannot refuse a later format, so the reader has to ship
in 1.0. The parity `VERSION` has had five commits and no reader. The parity surface is
already versioned by the Rust SDK's own row: "Parity surface change" is a major there. The
conformance kit has its own `VERSION`, with a reader, for an outside implementer. Keeping the
two files with a note that nothing reads them keeps the chore and admits it buys nothing.

**Touches.** One comparison in the bundle reader, with its refusal test. Two deletions. The
"Parity surface version" paragraph and step 2 of the release process in `VERSIONING.md`. One
pull request, CLI minor.

**Gate.** The refusal test. For the files, one assertion in `versioning_layers`: every
tracked `VERSION` file is on a list of files with a named reader.

**Answers.**

- Whether `parity/VERSION` was meant to equal the CLI's version: it does not, and it goes.

**Decided 2026-12-24.** Accepted as recommended: "Reader for one, delete two".

**Still open.**

- Whether anything outside this repository reads either file. Nothing here can check that,
  and the deletion goes ahead without the answer.

#### D10. `yidam-core` and 1.0 (#2599)

**Recommend.** Decline, as the issue's first shape. `yidam-core` stays at 0.x. `VERSIONING.md`
says a CLI 1.0 does not promise the crate, and that the crate may not reach 1.0 until its
data types are `#[non_exhaustive]` and have constructors.

**Why.** The crate is published so that the CLI can be. No consumer has asked for it, and
`VERSIONING.md` already names that as the condition for treating an SDK as a product. At 0.x
the attribute costs one ordinary breaking minor whenever it is wanted. So staying at 0.x
defers the cost and forecloses nothing. Publishing a 1.0 without the attribute is what could
not be taken back. Adding it now changes 39 types, every literal that builds one, and both
other SDKs' parity code, for a promise nobody has asked for.

**Touches.** One paragraph in Layer 2 of `VERSIONING.md`. Documentation only.

**Gate.** One assertion in `versioning_layers`: the manifest's major is 0, or no public
struct in `yidam/sdks/rust/src` lacks the attribute. It passes today on its first half.

**Answers.**

- Whether the TypeScript and Python SDKs face the question: no. Neither is published.

**Decided 2026-12-24.** Accepted as recommended: "Stay at 0.x, outside".

**Still open.**

- Whether anything outside this repository depends on the crate. crates.io can answer, and
  this RFC did not ask it. The answer would not change the decision.

### 3. Contracts and compatibility

#### D7. Exit codes (#2596)

**Recommend.** Split them before 1.0.

| Code | Meaning |
|---|---|
| 0 | The command ran, and any gate passed |
| 1 | A gate ran and the repository failed it. The report says why |
| 2 | The command could not run: a usage error, a file that does not load, any other error |

A panic exits 101 and is a defect, outside the table.

**Why.** The code already knows the difference. `main` asks whether the error is a
`GateFailed` to decide whether to print it, and then exits 1 either way. A CI script cannot
tell a corpus that fails `lint` from an install that is broken. After 1.0 the split is a
major. No derived workflow breaks on it, because a non-zero code still fails the step. Code 2
is where clap already puts usage errors, and it follows `grep` and `diff`.

Freezing the three codes as they are costs less today. It needs the same table and the same
RFC-0001 amendment, and it makes the split a 2.0 matter.

**Touches.** One line in `main`. An audit of commands that return a plain error as a verdict,
so that each becomes a `GateFailed`. `vocabulary --check` is one to read first. Each sentence
in `docs/cli-reference.md` that names an exit code. A dated amendment to RFC-0001 saying the
per-case `exit.toml` was never written and where the table lives. One pull request, CLI
minor, with an upgrade note.

**Gate.** The table is written once, in `docs/cli-reference.md`. A suite test reads it and
runs one command per row.

**Answers.**

- Whether scaffolded workflows branch on the difference: no. The scaffolded `watch.yml`
  tests its round for non-zero and no more. A comment in the scaffolded `mise.toml` records
  "1 against an unreachable dependency", and that figure becomes 2.
- Whether the split breaks a derived repository's CI: no. It can break a script that compares
  the code to 1 exactly, and the upgrade note says so.

**Decided 2026-12-24.** Accepted as recommended: "Split: 0 / 1 / 2". "Could not run" shares 2 with usage errors.
The freeze was declined, and so was a code 3.

**Still open.** Nothing.

#### D8. Text output (#2597)

**Recommend.** The issue's own rule. Text is for a person and may change in any release.
`--format json` is the contract. One line is excepted: the first line of `yidam --version`
keeps its form, because the template's own task reads it.

**Why.** The practice is already this, and two upgrade notes in `cli/v0.28.0` say so. Keeping
the promise needs a gate over every text golden against the last release, and it would have
refused both of those changes, each of which made the output better.

The "byte-stable" sentence has a source. RFC-0001 calls report text "the byte-for-byte
contract", and it means that three implementations render one version alike. That holds, and
the parity goldens hold it. It was never a promise across releases.

Files that `regen` writes into a repository are not terminal text. A change to one shows up
as `regen --check` failing after an upgrade. That is D3's event, and it gets D3's rule: a
minor may do it, and an upgrade note names it.

**Touches.** One sentence in `docs/cli-reference.md`, and one in the reader's versioning
page. Documentation only.

**Gate.** None for text, by design. One test pins the form of the `--version` line.

**Answers.**

- Whether anything parses text today: one template task, and only that line.

**Decided 2026-12-24.** Accepted as recommended: "Text is for people", with the exception for the first line of
`yidam --version`.

**Still open.** Nothing.

#### D11. A corpus an older release wrote (#2600)

**Recommend.** Commit a small corpus as a released binary wrote it, with nodes, edges, a lint
baseline, findings records and receipts. Every later build loads it, and reports at least
every finding recorded with it. Add one at 1.0.0 and one at each release that ships a
migration.

**Why.** Fixtures are rewritten when the format moves, so they show only the current format.
The one kept fixture holds no domain. A fixture for every release costs more than it tells,
since most releases move no format.

"The same verdicts" cannot be the assertion, because D3 lets a minor add a check. The
assertion is a floor. Every recorded check id and node pair is still reported at the same
severity or a higher one, unless D2's ledger records that the check left. New findings pass.

A fixture can be written at any time from a released binary, so nothing here is one-way.

**Touches.** One fixture directory with a recipe, in the form of `upgrade-from-v0.15.0`. One
suite test. The first fixture is written by the latest release when the pull request opens,
so the gate is proven before 1.0. One pull request, with no bump.

**Gate.** The suite test.

**Answers.**

- One per release or per format change: per format change, and one at each major's start.
- Whether it starts at 1.0: it starts now, with the latest release.

**Decided 2026-12-24.** Accepted as recommended: "Keep one, assert a floor".

**Still open.**

- Whether the `cli/v0.15.0` fixture should gain a domain as well. Its recipe would have to
  author one with that binary. The owner was not asked.

#### D12. The plugin and the binary (#2602)

**Decided 2026-12-24: the release ref.** This RFC first recommended the decline. The owner
chose the issue's second shape, and this section is written for it. The decline's argument is
kept under "Alternatives considered".

**The decision.** The marketplace entry stops naming a directory of the default branch. It
names the plugin's directory at a ref, and a release moves that ref. The plugin a user
installs is then the one the last `cli/v*` release shipped.

**The mechanism, as the documentation states it.** The first draft listed this as not
checked. It was read on 2026-12-24 from the Claude Code plugin marketplace reference.

- A plugin entry's `source` is a relative path or an object. One object type is `git-subdir`,
  with the fields `url`, `path`, `ref` and `sha`: "One subdirectory of a git repository,
  fetched with a sparse checkout".
- `ref` is "a branch or tag. Defaults to the repository's default branch."
- A relative path, which is what the entry holds today, has no `ref` field.
- The version in `plugin.json` decides whether an install is current, ahead of the commit: "a
  ref that moves without a version change leaves users on the cached copy."

So the entry becomes:

```json
"source": {
  "source": "git-subdir",
  "url": "goedelsoup/yidam",
  "path": "yidam/plugin",
  "ref": "plugin-release"
}
```

> **Amended 2026-12-25 (#2734): `url` shipped as the full address.** The example's
> `"goedelsoup/yidam"` is `"https://github.com/goedelsoup/yidam.git"` in
> [`marketplace.json`](../../.claude-plugin/marketplace.json). The shorthand can clone over SSH,
> which fails for a person with no GitHub SSH key. `source`, `path` and `ref` shipped as shown.

`plugin-release` is a branch, not a tag. A branch can move, and it adds no fifth prefix to
the tag list, which was the README's objection to a tag. The marketplace file itself is still
read from the default branch, so `/plugin marketplace add goedelsoup/yidam` does not change.

**The release step.** `.github/workflows/release.yml` already runs on a `cli/v*` tag and
publishes the binaries. It gains one last step, after the assets are up: push the tagged
commit to `refs/heads/plugin-release`. It runs last so that the plugin never names a binary
nobody can download. It refuses a move that is not a fast-forward, as `tap.yml` refuses a tag
that is not the latest release. `release.sh` does not change. It creates the tag, and the
workflow the tag starts does the rest.

The branch has to exist before the entry names it. So the implementing pull request has two
parts in order: create `plugin-release` at the latest release, then merge the manifest edit.

**Why this holds.** `plugin_version.rs` already fails when the plugin's files differ from the
last `cli/v*` release and its version is not higher. That gate was written for a marketplace
on the default branch, where it was an approximation. With a ref that moves only at a
release, it is exact: every move of the ref carries a higher version, so every install
updates.

**Touches.** The `source` object in `.claude-plugin/marketplace.json`. One step in
`release.yml`. The "Releasing" section of the plugin README, and the header comment of
`plugin_version.rs`, which both say the marketplace reads the default branch. One pull
request, with a plugin version bump and no CLI bump.

**Gate.** Two, and one check after a release.

- A gate test reads `marketplace.json` and asserts the `git-subdir` source, its path and its
  ref. It asserts that `release.yml` pushes to that same ref, so the two cannot name
  different branches.
- `plugin_version.rs`, unchanged in what it asserts.
- `install-channels.yml` is dispatched after each release. It gains one check: the ref and
  the latest `cli/v*` tag are the same commit.

**What an existing install sees.** A user who installed from the default branch keeps the
marketplace they added. Nothing has to be added again.

- At the next marketplace refresh and plugin update, Claude Code computes the plugin's
  version from the ref. Where it differs from the installed one, the install is replaced with
  the released copy.
- A user who installed between releases holds files newer than the release. They move back to
  the released copy, or stay where they are until the next release if the two versions read
  the same. Either way the next release brings them level.
- Auto-update is off by default for a marketplace like this one, so the change arrives when
  the user runs the update. The implementing pull request says this in an upgrade note.

**What it does not fix.** The ref follows the latest release, and a user's binary may be
older than that. A plugin updated past the binary still names things the binary lacks. The
binary already says so: an unknown command or flag prints which binary answered and that it
may be older, and an unknown tool is refused with a frozen code. The README says this is the
case to upgrade the binary for.

**The copies of a skill.** In Claude Code the plugin's files are the skills. Elsewhere the
binary serves its compiled copy as prompts. A corpus's own skill of the same name shadows
both, as `prompts.rs` already says. At a release the first two are now the same text.

**Answers.**

- Which copy wins: the plugin's in Claude Code, the binary's elsewhere, the corpus's over
  both.
- Whether the plugin can lead a release: no longer.

**Still open.**

- Whether an update that lowers the version replaces the install. The documentation describes
  the comparison as a match and does not say more. It was not tried.
- Whether the Codex and Antigravity installs can follow the same ref. Their manifests live in
  the same directory, and how each harness fetches them was not read.
- Whether the plugin, now released with the binary, joins the 1.0 promise. It keeps its own
  0.x version here, and the owner was not asked.
- The branch's name.

#### D13. The HTTP transport (#2603)

**Recommend.** A `transport` section in `tools.json`, under the same digest and the same
version. It lists the three paths and the OAuth metadata path, their methods, the statuses the server answers before a
request reaches a tool, and the refusal codes those answers begin with.

**Why.** A deployment's probe path is read by a manifest somebody else wrote. A status a
client retries on is read by code. Both are contract. A document and ledger of its own would
be a second version for three paths, and #2598 is about versions that outlive their reason.
Declining means saying a probe path may move in a minor, to the reader #1238 added the
routes for.

A refusal's code, the word before the colon, is what a client matches. The words after it
are for a person. That is the rule contract 0.56.0 set for tool errors, applied here.

**Touches.** The section in `tools.json`, and the five places a bump edits. One contract
minor. One pull request.

**Gate.** A test that the routes and statuses `http.rs` serves are the ones declared, in the
way the tool list is held. D4's comparison then reads the section like any other.

**Answers.**

- Whether a probe path is part of the promise: yes.
- Whether refusal strings are matched: the code is, the words are not.

**Decided 2026-12-24.** Accepted as recommended: "Section in tools.json". The OAuth metadata path is in the section.
Response headers are out.

**Still open.** Nothing.

#### D14. Prompts and resources (#2604)

**Recommend.** The resource URI templates and the five methods enter `tools.json`, under the
same digest. The shape of a prompt enters with them. Prompt names do not. The parity README
says a client lists prompts and does not depend on a name.

**Why.** RFC-0005 already calls the `yidam://` scheme normative, and nothing versions it. The
templates are few, and every server serves the same ones. Prompt names are different. A
corpus serves its own skills, so the set differs per corpus and no contract can list it. The
plugin's thirteen are the same everywhere at one release, and D12 now moves them only at a
release. Their names still stay out. A renamed skill would otherwise be a contract major, and
a client that hardcodes one of the thirteen breaks on the first corpus whose own skill
shadows it.

A name can be frozen later, as an addition. It could not be unfrozen.

**Touches.** A `resources` section in `tools.json`, one sentence in the parity README, and
the five places a bump edits. One contract minor. One pull request, after D13 or with it.

**Gate.** A test that the served templates equal the declared ones. D4's comparison covers
the section.

**Answers.**

- Whether a skill's name is contract: no. Its presence in a list is the client's to read.
- Whether a corpus's own skills belong in the contract: no.

**Decided 2026-12-24.** Accepted as recommended: "Resources in, names out". It was chosen knowing that D12 had
changed. A weaker promise for the plugin's thirteen names, such as a deprecation window, was
declined.

**Still open.** Nothing.

### 4. Where two answers must agree

- **D1 and D2.** The roster carries each name's tier, and the tier picks the removal rule. D2
  can land first with every name `stable`. D1 then adds the column's other values.
- **D2 and D3.** D3's gate is a clause on D2's, and it needs the severity column.
- **D3 and D11.** A minor may add findings, so the kept corpus asserts a floor, not equality.
- **D4, D13 and D14.** One contract, one digest, one version. The transport and the resources
  are sections of `tools.json`, so D4's table and gate cover them with no second ledger.
- **D5 and D11.** D11 is a newer binary on an older corpus, and D5 the reverse. They share a
  fixture. D5's floor says how far back a kept corpus has to stay loadable.
- **D12 and D14.** D12 now moves the plugin's skills only at a release. D14 still keeps
  prompt names out of the contract, and its reason no longer rests on the plugin's clock. It
  rests on the corpus, whose own skills differ and shadow the plugin's.
- **D5 and D9.** Both give an older reader one line to say when it meets something newer.
- **D6 and D5.** With `template` gone, `release` is the one version a pin records.

### 5. Order of implementation

D1 and D2 come first because five later gates are clauses on them. Each step is one pull
request.

1. **D2.** The roster, the ledger and the history gate. It is inert until a release carries
   the roster, so it leads.
2. **D1.** The tier table, and the tier column in the roster.
3. **D7.** Exit codes. One-way, and it changes what tests assert, so it goes early.
4. **D3, D8, D10.** Rows and paragraphs in `VERSIONING.md`. D3 adds its clause to D2's gate.
5. **D4.** The contract's section and its structural gate.
6. **D13, then D14.** Two contract minors, both before contract 1.0.0.
7. **D5 and D9.** The two readers that a 1.0 binary must contain.
8. **D6.** The template fold, before the last 0.x release, so that no `v*` tag follows it.
9. **D11.** The kept corpus. A second one is written at the release candidate.
10. **D12.** The release ref. The branch is created at the latest release, then the manifest
    edit merges. One release has to pass before the `install-channels` check has run once.
11. **The tier audit.** Not a decision here. It is the last pull request before 1.0.

### 6. What cannot wait for 1.1

A choice is one-way when a released binary, or a promise already made, cannot be changed
afterwards.

| Before `cli/v1.0.0` | Why it cannot follow |
|---|---|
| D7, the exit codes | A script may compare a code. Changing one is a major |
| D5, the newer-corpus reader | A 1.0 binary in the field cannot learn to read the pin later |
| D9, the `bundle_version` reader | The same, for a bundle |
| D1's audit | A stable surface cannot be demoted to experimental in a minor |
| D2, one release ahead | The gate needs a released roster to compare against |
| D13 and D14, before contract 1.0.0 | Later they are additions and still possible. What 1.0.0 lists is frozen |
| D3 and D8, as written | Each chooses the looser promise, which is the only one that can be revised |

D10 is on this list by its absence. `#[non_exhaustive]` is one-way only for a crate at 1.0,
so the recommendation is to not take the crate there.

## What this does not touch

- **The date of 1.0.** Nothing here says when. It says what has to be true first.
- **The editors.** `editor/v*` and `edit/v*` keep their own versions. `format_version` is
  what they negotiate on, and only D2 and D3 touch its table. #2594 is the editor's question.
- **The bootstrap protocol.** Layer 3 is unchanged.
- **The implementation.** This RFC edits no code and no versioning document. Each decision
  becomes its own pull request, against the issue that asked for it.

## Migration & compatibility

This RFC changes nothing a derived repository can observe. The decisions, once
built, change these things:

- **D7** changes an exit code from 1 to 2 where a command could not run. A step that fails on
  non-zero behaves as before.
- **D6** stops writing `template` into `.yidam.toml`. A pin that has it keeps it until the
  next re-vendor, and every reader tolerates it.
- **D9** makes a bundle with an unknown `bundle_version` a refusal. Every bundle written so
  far says "1".
- **D13 and D14** are contract minors. A client reads two new sections or ignores them.
- **D12** changes where an installed plugin comes from. A user keeps the marketplace they
  added. Their next update takes the released copy, which can be older than the one they
  hold. D12 says what each kind of install sees.
- **D1, D2, D3, D4, D5, D8, D10 and D11** add gates, text or a clearer error.

## Alternatives considered

Each decision's "Why" names the shapes it set aside. Three alternatives span the set.

- **Decline all fourteen and cut 1.0 as the tree stands.** Every surface is then equally
  frozen, with one gate that reads history. The first removal is a 2.0, or it is `reconciled`
  again.
- **Promise more.** Warning-first checks, stable text and a 1.0 crate are each a real
  promise. Each needs a gate this project does not have, and none can be withdrawn after 1.0.
  The looser position can be tightened in any minor.
- **One RFC per issue.** Fourteen documents would repeat the same evidence, and the
  agreements in §4 would have no home.
- **D12 as first recommended: decline.** Keep the marketplace on the default branch and say
  in the README what a user sees. The argument was that the plugin leads by at most one
  release, that the binary already names itself when it is too old, and that a release ref
  costs a release step. The owner declined it on 2026-12-24. A declared minimum version was
  the third shape, and it stays set aside: between releases it would name a binary that does
  not exist.

## Open questions

The first draft listed four questions whose answers change other decisions. All four were
answered on 2026-12-24, each as recommended:

1. **D1's window.** A stable surface leaves at a major. D2's table stands.
2. **D3.** Checks do not land at warning first. D11 asserts a floor.
3. **D7.** The codes split. The audit is needed.
4. **D6.** The template folds. The pin records one version, and D5 compares that one.

What is still open is listed at the end of each decision. None of it blocks a decision from
being built. Two items have a deadline: D1's audit of which surfaces are `experimental` comes
before 1.0, and D12's question about a lowered version is answered by trying it in the
implementing pull request.
