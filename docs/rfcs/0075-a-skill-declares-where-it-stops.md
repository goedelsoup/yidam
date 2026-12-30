# RFC-0075 — A skill declares where it stops

- **Status:** Implemented
- **Surface:** `path yidam/plugin/skills/running-a-round/skill.toml`
- **Track:** I58
- **Relates to:**
  - #1913 (a skill states its inputs, outputs and stop conditions in prose only)
  - #1677 (the MCP tools declared no output schema). This is the same gap one layer up, and
    `outputSchema` is the precedent for a declaration that a gate holds the surface to.
  - RFC-0005 (the MCP tool contract), whose tool names and tiers the declaration is checked
    against.
  - RFC-0012 (the elector seat)
  - RFC-0026 §9 (the seat’s declaration). This shows what a declared, refusable run already looks like where yidam does the running.
  - RFC-0026 §7.1 (the receipt says what ran). This is the reader that has no run to read here
    (§6).
- **Versioning layers touched:**
  - **Template.** One `skill.toml` beside each `SKILL.md` under `yidam/plugin/skills/`, and new
    tests in `yidam/cli/tests/suite/claude_plugin.rs`.
  - **Nothing else.** No CLI command, lint check, MCP contract field, parity fixture or SDK
    changes. A derived repository holds no `yidam/plugin/`, so it owes nothing and no upgrade
    note is filed.
- **Downstream reference case:**
  - NVIDIA/auto-ontology at `db106c3`, as #1913 cites it. Each skill there ships
    `assets/runtime-contract.yaml`. Per workflow it declares input and output artifacts with
    `required_fields`, the statuses a run may end in, the gates between steps, and
    `fail_closed_when`. `dev_tools/check_skill_claims.py` checks that what a skill names
    exists in the code. yidam already has that second half (§Problem). This RFC borrows the
    first half, narrowed to what a plugin skill here can be held to.

## Summary

Each plugin skill gets a `skill.toml` beside its `SKILL.md`. It declares the corpus state the
skill is for, the contract tools it calls, and each place it stops, with the status a run ends
in there. A gate in `claude_plugin.rs` holds three things to agreeing with the declaration: the
skill's prose, the plugin README's `Calls` column and `mcp-contract.json`. A sentence that tells
an agent where to stop can then only be removed together with its declaration, and a reviewer
sees both go. Two of the three readers #1913 suggested are not built, and §6 gives the reasons:
`dispatch` refusing a seat whose inputs are missing, and a receipt recording the status.

## Problem

### What is gated today

`yidam/cli/tests/suite/claude_plugin.rs` reads the eleven skills under `yidam/plugin/skills/`
and checks the *words* each one uses:

- `every_skill_declares_the_name_of_its_own_directory` (`:239`). `name` equals the directory,
  and `description` runs past 40 characters.
- `every_name_a_skill_writes_in_code_font_is_one_the_contract_defines` (`:310`). A bare
  lowercase backticked word must be one `mcp-contract.json` defines.
- `every_contract_tool_is_named_by_some_skill` (`:385`) is the converse over tool names.
- `every_skill_says_which_of_the_two_states_it_is_for` (`:635`). The description says "a
  .yidam/ directory" or "no .yidam/ directory", and never both.
- `every_skill_the_plugin_ships_is_named_where_the_plugin_is_documented` (`:1025`). Each skill's
  name appears in `yidam/plugin/README.md` and `docs/mcp-server.md`.

That is the half `check_skill_claims.py` covers: what a skill names exists. Nothing checks the
*shape* of what a skill promises: where it stops, what it ends in, which tools it calls.

### Where the skills stop, in prose

Read at `7840217c`, five of the eleven skills name a place where a run ends before the work is
finished. Every one is a sentence in the body:

| Skill | Line | The sentence | Ends |
|---|---|---|---|
| `running-a-round` | 61 | "Stop when the first `next` item is a `person` act, or `next` is empty." | handed back |
| `running-a-round` | 42 | "Undo it, say what happened, and stop" | undone |
| `starting-a-corpus` | 39 | "Three questions, and wait for the answers" | asked |
| `starting-a-corpus` | 112–114 | "Say so: the person restarts Claude Code" | handed back |
| `starting-a-session` | 73 | "leave the writing to the person you are working with" | handed back |
| `storing-an-artifact` | 53 | "Say what was refused; do not edit the file to clear it." | refused |
| `upgrading-a-corpus` | 37 | "Tell the person what the notes ask before acting." | asked |

The other six (`citing-a-dependency`, `linking-a-node`, `reading-a-corpus`,
`resolving-in-a-sangha`, `tagging-a-claim`, `writing-a-corpus-commit`) carry prohibitions such
as "Do not commit it" and fallbacks such as "run `yidam lint` … instead". None of those ends a
run early. Both skills that call an `act`-tier tool (`cycle`, `propose`) are among the five.
Those are the two where a stop that silently goes missing costs the most: the next sentence an
agent acts on writes.

An edit that drops one of these sentences leaves a skill that still loads and still passes every
test above. The agent then stops somewhere else, or nowhere.

### Two copies of what a skill calls already disagree

The plugin README holds the only structured record of what each skill uses, a table with a
`Calls` column (`yidam/plugin/README.md:21-33`). No test reads that column. The `:1025` gate
asks only that each skill's name appears somewhere on the page. Intersecting each skill body's
backticked words with the contract's tool names gives the table below. Five of the eleven bodies
name a tool their `Calls` cell does not:

| Skill | Named in the body | In the `Calls` cell |
|---|---|---|
| `citing-a-dependency` | `check_citation`, `get_node`, `retrieve` | `check_citation` |
| `linking-a-node` | `licensed_edges`, `neighbors` | `licensed_edges` |
| `reading-a-corpus` | thirteen tools | `retrieve`, `get_node`, `query`, … |
| `running-a-round` | `check_subject`, `cycle`, `propose` | `cycle` |
| `tagging-a-claim` | `claim_tags`, `claims`, `open_questions` | `claim_tags` |

Some of those are calls the cell left out: `running-a-round` drafts commits through `propose`
(line 32) and asks for a subject `check_subject` accepts (line 55). Others are mentions, such as
`citing-a-dependency` contrasting its tool with `retrieve`. The page cannot say which, because
neither the prose nor the table declares it.

## Proposal

### 1. The declaration

A `skill.toml` in each skill's directory, beside `SKILL.md`. For `running-a-round`:

```toml
# What this skill is for, and where it stops. Read by tests/suite/claude_plugin.rs.
state = "corpus"
calls = ["cycle", "propose", "check_subject"]

[[stop]]
when = "Stop when the first `next` item is a `person` act, or `next` is empty."
ends = "handed-back"

[[stop]]
when = "Undo it, say what happened, and stop"
ends = "undone"
```

- `state` is `corpus` or `no-corpus`. It is the fact the description already states in words
  for `:635`.
- `calls` lists the contract tools the skill calls, in any order and with no repeats. An empty
  list is written `[]`, as for `starting-a-corpus`.
- Each `[[stop]]` has a `when`, a sentence quoted from the body, and an `ends`, a status from
  §2. A skill whose body names no stop declares no `[[stop]]` table.

The test reads the file with `#[serde(deny_unknown_fields)]`, so a misspelt key fails. It is a
sibling file and not frontmatter, for the reasons in §Alternatives.

### 2. The status set

`ends` takes one of four values:

| Status | A run ends here when | Motivating sentence |
|---|---|---|
| `handed-back` | what is left is a person's act, and the skill reports it as theirs | `running-a-round:61`, `starting-a-corpus:112`, `starting-a-session:73` |
| `asked` | the skill cannot go on without an answer, and has put the question | `starting-a-corpus:39`, `upgrading-a-corpus:37` |
| `refused` | a rule the skill does not own forbids the act, and the skill says which rule | `storing-an-artifact:53` |
| `undone` | the act made a gate worse, so the skill reverted it | `running-a-round:42` |

A run that meets no declared stop ends `done`. No stop may declare `done`, because a stop is a
place a run ends *short* of done.

`refused` is the one word shared with `dispatch`'s `Outcome`
(`yidam/cli/src/cmd/dispatch/mod.rs:297-309`). It means the same there: an act was not taken,
and the report names why. The other four outcomes there describe a launched process's writes
and exit status (`proposed`, `unchanged`, `dry-run`, `failed`), and an agent following prose
has neither. A seat has no `asked`, because it cannot put a question to a person mid-run.

Nothing records which status a run ended in (§6). The set is closed now so that a later reader
does not have to reconcile free text written before it existed.

### 3. What the gate checks

New tests in `yidam/cli/tests/suite/claude_plugin.rs`. Each one reads every skill directory
`skills()` (`:54-78`) discovers:

1. **Every skill directory holds a `skill.toml`, and it parses.** A missing file fails with the
   directory named, the same way a missing `SKILL.md` panics in `skills()`.
2. **`state` agrees with the description.** `:635` then reads `state` and checks the
   description's sentence against it. The sentence stays, because Claude Code matches on the
   description and never reads the declaration.
3. **Every name in `calls` is a contract tool**, taken from `mcp-contract.json`'s `tools[].name`.
4. **Every name in `calls` is backticked in the body.** A declared call that the prose never
   mentions is a call no agent was told to make. The converse is not required: §Problem
   shows mentions that are not calls.
5. **The README's `Calls` cell names only tools in `calls`.** It may name fewer, since a cell
   ending in `…` summarises. It may not name a tool the declaration does not.
6. **Every `stop.when` occurs in the body**, compared after collapsing runs of whitespace to
   one space, because the prose wraps and a quoted sentence can cross a line break.
7. **Every `ends` is one of the four statuses.**
8. **A skill whose `calls` includes an `act`-tier tool declares at least one stop.** The tier
   is read from the contract, so a tool moved into `act` makes this check apply to every skill
   that calls it.

Check 6 is the one #1913 asks for. With it in place, removing a stop sentence fails the build
until the declaration loses the same stop, and that edit shows in review as a deleted promise.

### 4. The README's `Calls` column becomes a checked copy

Check 5 makes the table a summary of the declaration, not a second source. The five rows that
disagree today get fixed when the declarations are written. In each case the fix is one of two
edits: add the missing call to the cell, or decide the body's word was a mention and leave both
alone.

As built, two cells gained calls. `running-a-round` drafts commits through `propose` and checks
their subjects with `check_subject`. `linking-a-node` tells an agent to read `neighbors` when the
class contract is absent. The other three rows are mentions. `citing-a-dependency` contrasts its
tool with `retrieve` and `get_node`. `tagging-a-claim` says which tools list a tagged edge.
`reading-a-corpus` names `licensed_edges` only among the tools a server without class
declarations refuses.

### 5. Build order

All eleven declarations land in the same change as the gate. A gate that lands first fails on
every skill. Declarations that land first are read by nothing, and any of them could be wrong
when the gate arrives.

## What this does not touch

- **`dispatch` and seats.** `dispatch` runs elector seats, not skills. A seat already declares
  its `run` and `reads` (`Declaration`, `yidam/cli/src/cmd/dispatch/mod.rs:167-182`, with
  `deny_unknown_fields`). `prepare` (`:499-585`) refuses a seat whose declaration is missing or
  empty, or whose row does not describe what would run, before it launches. That reader
  already exists, for the thing `dispatch` runs.
- **Receipts.** A receipt (`yidam/cli/src/cmd/run/receipt.rs`, `.yidam/runs/<step>.yml`)
  records a run yidam executed. Claude Code runs a plugin skill, and yidam never sees that run
  start or end, so it has nothing to write a receipt about.
- **A corpus's own skills under `.yidam/skills/`.** They carry `status: built | stub`, read by
  `skills-index` and the `skill-status-unstated` lint check
  (`yidam/cli/src/cmd/lint/skills.rs`). Holding them to declared stops would be a new lint check
  over corpus files. That is a larger change and belongs in its own issue, after this one shows
  whether plugin skills get value from it.
- **The prelude's `bootstrap` skill** (`yidam/prelude/skills/bootstrap.md`). It is a single
  file, not a directory, and a derived repository vendors it. A sibling file would be vendored
  too.
- **`SKILL.md` frontmatter.** Its two keys stay as they are.

## Migration & compatibility

No versioning layer bumps. The change sits entirely in the template's plugin directory and its
test suite.

A plugin user receives one more file per skill directory. Claude Code reads `SKILL.md` and
loads other files in a skill directory only when the skill's text links them. No skill links
`skill.toml`, so it never enters an agent's context. It costs one small file per installed
skill.

A derived repository receives nothing, since `yidam/` is not vendored into one.

## Alternatives considered

- **Keys in the `SKILL.md` frontmatter.** This is one file instead of two, but the header
  belongs to Claude Code. The test parses it flat on purpose (`claude_plugin.rs:83-95`:
  "reaching for a YAML parser here would accept documents Claude Code does not"). A nested
  `stop:` list would need a YAML parser and keys Claude Code does not define. Placing the
  declaration in a sibling file keeps that header in the format Claude Code defines.
- **One `skills.toml` for the whole plugin.** This would be one more list of which skills exist,
  and `skills()` discovers skills rather than listing them so that there is no such list. A
  skill added without a row would pass. With the sibling file, check 1 catches it.
- **auto-ontology's artifact contracts** (inputs and outputs with `required_fields`, and gates
  between steps). A plugin skill's input is the corpus state plus the answers of the tools it
  calls. Those answers' fields are already declared and gated per tool by `outputSchema`
  (#1677, `mcp_serve.rs:582-590, 671-680`). Declaring them again per skill would copy the
  contract. `state` and `calls` point at it instead.
- **Require `calls` to equal every tool the body names.** That is stricter and simpler to
  check. It would fail on the mentions in §Problem, or force the prose to stop contrasting
  tools, which is something the prose does on purpose.
- **Keep it in prose.** That is the status quo. A missing stop sentence is noticed when an
  agent fails to stop.

## Open questions

1. **Does a skill run ever leave a record?** The nearest thing is `yidam cycle --since-last
   --record`, which `running-a-round` runs at the end of each round and keeps under
   `.yidam/loop/`. A status written there would be the first reader of `ends`. Written: no
   record. §2 closes the set anyway. **Answered in part 2026-12-23 (#2421):** each act leaves
   one. See the amendment below.
2. **Should the status set and `dispatch`'s `Outcome` be one type?** They share `refused`, and
   elsewhere they describe different runs. Written: two sets, since outside `refused` no
   status here has a counterpart there.
3. **Should a mention be declared as one?** A `mentions` list would let check 4 run both ways.
   Written: no. §Problem counts seventeen words beyond the `Calls` cells, over five skills,
   and most of them are mentions. That list would be one nothing else reads.
4. **Do a corpus's own skills follow?** See §What this does not touch. Written: not here.

## Amendment — an act leaves a record (2026-12-23)

[#2421](https://github.com/goedelsoup/yidam/issues/2421) found that `undone` was a status nobody could
read afterwards. `running-a-round` undid the act, said so, and the sentence went with the session. The
next run could try the same act again.

**The skill now settles each act as it learns what became of it.** `yidam cycle settle` commits one entry
to the ledger of acts, and `yidam cycle acts` reads them. The outcomes are `kept`, `undone` and `refused`.
They describe an *act*. §2's four statuses describe where a *run* ended, and still have no reader.

**The ledger is an orphan branch, `yidam/acts`,** on [RFC-0055](0055-watch-ledger-off-main.md)'s
argument. A commit per act on the working branch would put bookkeeping in the history of what a corpus
knows. A custom ref would not arrive with a clone.

**It differs from the watch's ledger in one way: each entry is a file.** The watch has one writer, whose
rounds are serialised. The loop has as many as there are sessions. One appended file conflicts whenever two
ledgers merge, and files of their own never do. So a writer that loses the branch to another rebuilds on the
winner, and one that finds a diverged remote-tracking ledger joins it.

**The branch is meant to be pushed, so an entry holds little.** An argv is stored only where it is one yidam
hands out. `Actor::tool` takes a member of that roster, so a new act cannot be handed out without deciding
what the ledger keeps of it. A finding is a check name and a count. The commits name nobody.
The reason is free text, because a closed set of reasons would say less than the gate counts beside it
already do. It is one short line, and nothing checks it for a secret.

**The CLI pushes nothing.** It prints the push. A ledger nobody pushed is lost with its checkout, and the
skill's hand-back says so.

**An undone act is not epistemic.** It opens no question. Proposing one from an act that keeps failing is
[#1909](https://github.com/goedelsoup/yidam/issues/1909)'s shape, and is not done here.
