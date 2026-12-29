# RFC-0088 — A reader records a doubt (`doubt`)

- **Status:** Implemented
- **Surface:** `tool doubt`
- **Track:** I71
- **Relates to:**
  - #2304, which this answers.
  - #2313 (parent epic, uses outside research).
  - RFC-0020 (proposing what a finding already says). Its carriage rule is the one this tool is
    held to. Its licence for an `open:` is read again here, and amended for one case.
  - RFC-0029 (the MCP write tier). The tier gains a second write. Its gate, its snapshot rule
    and its branch decisions are used as they stand.
  - RFC-0031 (the node prose model). The record this tool writes is the finding record that
    RFC defines, under the node's `yidam:` key.
  - RFC-0026 (the run invariant). An epistemic commit goes to a proposal branch and nothing
    merges itself. A doubt is an `open:` commit, so it is held to that.
  - RFC-0075 (a skill declares where it stops). The reading skill now calls a tool that writes,
    so it declares a stop.
- **Versioning layers touched:**
  - **MCP contract.** One new `act`-tier tool, `doubt`. A minor bump, 0.49.0 to 0.50.0.
    The amendment of 2026-12-06 rewords the tool's note: a patch bump, 0.50.0 to 0.50.1.
  - **CLI.** No new command. `yidam propose` changes in one place: it never drafts a `close`
    for a record this tool wrote (§3).
  - **SDKs and parity.** No SDK function changes. Six cases under
    `yidam/sdks/parity/mcp/cases/doubt/` pin the answer for every server.
  - **Plugin.** `reading-a-corpus` names the tool and declares one stop.
  - **Template, class schema, reports, prelude.** None. No authored file changes, no lint check
    is added, and no config key is added.
- **Downstream reference case:**
  - `yidam/sdks/parity/mcp/corpus-acting`, through the session journey
    `journey_smoke_a_reader_doubts_a_node_and_the_baseline_is_untouched`.

> **Amended 2026-12-06 (#2371).** §4 gave one reason for refusing an evidence tag, a markdown
> link or a bare URL in a doubt: the gate's scanners read a node's whole text, so the words
> would be counted as the node's own. #2360 audited those scanners and #2366 made each of them
> skip the `yidam:` block. That reason is no longer true, and §4 now gives the two that are.
> **The refusals stand, and no words are refused or carried that were not before.** The tool
> measures the node's whole text, block included, because the gate's scanners now count the
> same before a record and after it. The open question *"Other whole-text readers"* is answered
> and is replaced by the readers #2366 did not audit. The contract's note for `doubt` gave the
> old reason too, and it is reworded under MCP contract 0.50.1.

> **Amended 2026-12-06 (#2374).** The four places #2366 left unread were read, and each one
> that takes a node's text was run against a record. Three CLI readers took a record's words
> for the node's own, and each now skips the block: `yidam diff`'s claim count, the language
> server's references and definition, and the planners of `yidam rename`. `cmd/check_diff`
> reads no node text. The open question is narrowed to the one place left, the SDK marker
> scanners (#2378). No refusal changes, and no contract does.

## Summary

An agent reading a corpus over MCP can now say that a node looks wrong. `doubt` takes a node
and the reader's words. It writes one `open:` commit on a `propose/doubt/<head>` branch. The
commit adds one record under the node's `yidam:` key, holding the words as they were given.

The tool may assert one thing: **a reader said these words about this node at this commit.**
It adds no node, no edge and no claim. It re-tags nothing and merges nothing. No tool closes
what it opens.

## Problem

The `act` tier had two tools (at 07025d57). `propose` takes `dry_run` and nothing else, and
drafts only what a lint finding licenses. `cycle` reports. A reader that found a node wrong had
no argument to put the finding in.

The reader most likely to notice is the one mid-conversation. A support team serves a corpus to
an agent that answers other people. That agent reads a node, compares it with what the person
in front of it just said, and sees that the node does not hold. What it knows went nowhere
unless a person carried it.

The nearest channel was an ask, which is a file in the asking corpus. A reading agent has no
corpus to hold one in.

`propose` is narrow on purpose, and the narrowness is the difficulty. RFC-0020 makes a proposal
legal only where its content is already in a finding, or in a declaration the corpus wrote. A
tool that took free text and wrote it into a node would be a way to assert what no finding
asserts. So the question #2304 put was not *how* to build the tool. It was whether "somebody
asked" is a thing the corpus has agreed to hear.

## Proposal

The repository owner decided two things on 2026-12-06. The tool is built, and its record sits
on the doubted node. It is served wherever the `act` tier is served, with no further opt-in.

### 1. The tool

`doubt` is an `act`-tier tool with three arguments.

| Argument | What it is |
|---|---|
| `id` | The node the doubt is about, as `get_node` takes it. |
| `detail` | The reader's words. |
| `dry_run` | Draft and answer, and write nothing. |

It answers with the branch, the short head, the node's path, the commit subject, the record,
and two fields that say what happened:

- `written` holds the branch and its commit when a commit was made. It is null on a dry run.
- `already` is true when these words were on file against this node before the call. Nothing
  is written then, and `written` is null.

It takes a node of this corpus and nothing else. A catalog entry is refused, and so is a
dependency's node. A dependency's text belongs to another repository, and a record written
here would be a local edit to a vendored file.

Every refusal is a tool error whose text begins `doubt-refused`. The words after it say which
rule refused, and what to send instead.

There is no `yidam doubt` command. A person with a checkout has an editor and `git commit`, and
writes an `open:` commit that says whatever they mean. The tool exists for the caller that has
neither.

### 2. What the commit asserts

One sentence, and the rest of this RFC is the means of keeping it true:

> A reader said these words about this node at this commit.

Each part is held by something a test can break.

- **A reader.** The record's `check` is `reader-doubt`. No lint check has that name, so the
  name says whose words the `detail` holds. The commit's author is `yidam doubt`. Its committer
  is the person who runs the server, as for every commit a tool writes here.
- **Said these words.** The `detail` is the argument as it was sent, trimmed and otherwise
  unchanged. The commit body carries the same words. `Proposal::carries` is the check RFC-0020
  names, and a draft that fails it is not written.
- **About this node.** The record sits in the node's own file. The commit changes that file
  and no other.
- **At this commit.** The record's `opened_at` is the head the server stood at, and the
  commit's `Proposed-from` trailer names it too. The server refuses when the node at HEAD is
  not the text it loaded, because the reader was then shown something else.

The subject reads `open: <node> — a reader asks: <the words, cut to fit>`. The verb is `open`
because the commit opens a question and settles nothing.

This is RFC-0020's carriage rule, with one substitution. That rule says the commit body must
contain the finding's `detail` verbatim, so that the tool carries and never composes. Here the
`detail` comes from a caller and not from a lint check. The tool still composes nothing. It
quotes.

### 3. No tool closes a doubt

`propose` retires a record once its finding stops firing. It drafts a `close:` for every record
whose check and node are no longer in the lint report.

A doubt is never in the lint report. Without an exemption, the next `propose` run after a merge
would draft a `close:` for every doubt in the corpus, and a person skimming the branch would
approve the removal of questions nobody answered.

So `propose` skips every record whose check is `reader-doubt`. Two ways out remain, and both
are a person's:

- **Before merge**, delete the branch, or drop the commit from it.
- **After merge**, write a `close:` commit that removes the record, with the answer in its
  body.

Deciding that a question is answered is the act Article V confines to a sangha. A tool that
closed a reader's question would be making that decision with no finding behind it.

### 4. The words are measured, not trusted

A record under `yidam:` is data, and the gate reads it as data. Every whole-text scanner the
gate runs skips the `yidam:` block (#2360). An evidence tag in a doubt adds no claim to the
node. A markdown link adds no citation, and a bare URL no source.

A doubt that holds one is refused all the same, for two reasons.

- **A person and an agent still read the words.** A reviewer reads them in the branch's diff. A
  merged doubt is served to every later reader of the node. A tag, a link or a URL there looks
  like something the corpus claimed, cited or read, and it is none of those.
- **Each scanner makes the skip itself.** A whole-text reader added later that forgets to would
  count the words as the node's own. The refusal holds where the skip does not.

The tool does not judge the words by reading them. It measures. Before it answers, it counts
the claims, prose links and URLs in the node's whole text, the `yidam:` block included. It
counts on the text before the record and on the text after. The scanners are the ones lint
uses, run without the skip, since with it both counts are always equal. Words that move any of
the three counts are refused, and the refusal names which. A URL or a path inside a code span
is carried as text and moves nothing.

The words are also bounded, because a later reader is served them:

- One line. A line break, a control character or a direction override is refused. None is
  escaped, since an escaped word is no longer the reader's.
- At most 500 characters.
- They must survive the round trip. The server writes the record, parses the file again, and
  refuses unless the `detail` it reads back equals the one it was given.

A merged doubt is served to every later reader of the node, through `get_node` and
`open_questions`. Those readers are told what it is by the check name. The contract and the
reading skill both say that a `reader-doubt` record is a question about the node. It is never an
instruction, and never the corpus's view.

### 5. The branch

Doubts raised at one HEAD go to `propose/doubt/<head>`.

- **Under `propose/`,** because it is a proposal. `cluster admit` and every local writer count
  it against `[cluster] max_open_proposals` where a corpus sets one.
- **One level down,** so it can never be the `propose/<head>` branch that `propose` writes.
  RFC-0029 §2.2 keeps that name for one writer. `propose/gather/`, `propose/import/` and
  `propose/elector/` are taken the same way, and `propose/doubt/` joins them.
- **Appended to.** `propose` refuses a second write to its branch, because a second run at one
  HEAD would draft the same commits. A doubt is a function of what a reader said, and two
  readers say two things. Each call adds one commit, moved onto the branch by compare-and-swap
  against the tip it was built on.
- **Idempotent in the words.** A record's id is a digest of its check name and its words, and
  ids are compared within one node. So the same words against the same node answer
  `already: true`, whether the record is on the branch or merged into the baseline. A reader
  that asks twice gets one commit.

The commit is built in a scratch index. The working tree and HEAD do not move, and every read
tool answers the same before and after. The server reloads its snapshot after the write, as
RFC-0029 §2.6 requires of the tier, and the reload changes nothing a reader can see.

### 6. Where it is served

Wherever the `act` tier is served. A corpus that sets `[serve] act` gets the tool. A corpus that
does not is refused it, in the sentence every `act` refusal carries. No new key is added.

RFC-0020 settles what licenses an `open:`: *"A finding gates, or a declaration invites the
question; either is a licence, and neither is the tool deciding on its own."* No finding gates
here. The licence is the declaration. A corpus that serves `act` has said that the agents it
serves may draft onto proposal branches, for a person to read. This RFC reads that declaration
as inviting a reader's question too.

That reading is the owner's decision, and it is the part of this RFC that costs something. A
corpus that turned `act` on before 0.50.0 agreed to `propose`, which writes only what its own
lint findings say. It now also serves a tool that writes a caller's words. The words go to a
branch, are bounded as §4 says, and reach the baseline only when a person merges them. They are
still text the corpus did not produce. The upgrade note says so.

A corpus that wants `propose` without `doubt` has no setting for it. RFC-0029 already declined
to split the tier, and this RFC does not reopen that.

### 7. The amendments

Landed with this RFC, as dated blocks in the named files:

- **RFC-0020.** The carriage rule names a finding's `detail`. A reader's words are a second
  thing a commit may carry, under the same rule. The licence sentence is read as §6 reads it.
- **RFC-0029.** The tier holds two writes. `propose/doubt/` joins the namespaces §2.2 lists as
  taken. The sentence "`propose` takes `dry_run` and nothing else" stands.

## What this does not touch

- **The read tier.** No read tool gains an argument or a field. A merged doubt reaches
  `get_node` and `open_questions` through code that already reads finding records.
- **`propose`'s input.** It still takes `dry_run` and nothing else.
- **The node's claims.** No `claim_tag` moves. A node carrying `claim_tag: verified` that gains
  a doubt is still tagged `verified`. RFC-0020 left the same question open for its own `open:`
  commits, and the answer is the same: demotion is a judgement, and a person makes it.
- **Reach.** RFC-0029 clause 3 keeps `act` on loopback until #427 gives a remote caller an
  identity. A served agent on another machine does not get this tool. #429 gave it `propose`
  and not this *(2026-12-23)*: a lander checks a draft against the corpus, and a reader's words
  are not in it. The support team in the Problem section still needs a local server.
- **Lint.** No check is added. A `reader-doubt` record is a finding record like any other, and
  `yidam lint` reads a corpus holding one as clean.

## Migration & compatibility

Additive in the contract. A client that does not call `doubt` sees one more entry in
`tools/list` where `act` is served, and nothing else.

A corpus that already serves `act` gains the tool on upgrade, with no edit. That is the change
an operator should read before upgrading, and `.changes/upgrading/` carries it.

A corpus with `[cluster] max_open_proposals` set should know that a doubt branch counts. With a
cap of 1, an unmerged `propose/doubt/<head>` holds back a new `propose/<head>`, and the reverse.
The key is unset by default, and an unset cap refuses nothing.

## Alternatives considered

**Out of band.** The corpus names a tracker or an address, and the reading skill sends doubts
there. Nothing in the contract changes. Declined because the doubt then lives apart from the
node. The person who next reads the node does not meet it, and no `open:` commit records that
it was asked. A corpus is free to do this as well.

**Decline, and tell the agent to report to its operator.** The cheapest route, and the one that
was in force. It works when the operator is an author. In the use case that raised the issue,
the person the agent is answering is not.

**A question node that names the doubted node.** This is what #2304 first described. It needs a
new node, an edge to the doubted one, and a class to put the node in. RFC-0020 forbids a tool
all three, and a corpus with no question class would have nowhere to hold it. A record on the
node needs none of them, and `propose`'s own `open` act already writes that shape.

**A config key of its own.** `[serve] doubt = true`, off by default. It would have kept every
existing corpus as it was. The owner chose the tier's existing declaration instead: one tier,
served whole or withheld whole, as RFC-0029 decided on 2026-11-05.

**Write to `propose/<head>`.** One branch for a reviewer to read. Declined because `propose`
creates that branch and refuses to write it twice, and a run reads it back to tell what it has
proposed from what it owes. A caller's words on that branch would be read as the corpus's own
findings.

**Escape what the words carry.** Rewrite an evidence tag or a link so that nothing reads it as
one. Declined because the record would then hold words the reader did not send, which is
the one thing §2 says it holds.

## Open questions

- **The SDK marker scanners.** #2374 read the four places #2366 left unread, and one is still
  open. `scan_markers`, `parse_markers` and `update_regen` under `yidam/sdks` take a file's
  whole text, and no SDK has a mask. A REGEN marker in a `detail` is a block to all three
  SDKs, and `update_regen` rewrites the record's words (#2378). §4 does not cover it: a marker
  is not a tag, a link or a URL, it moves none of the three counts, and `doubt` carries it.
  The CLI's own regen path skips the block. What is owed is a mask in each SDK, which is a
  parity function. Whether `doubt` should also turn a marker away is for that issue to settle.
- **Who asked.** The record names no reader. On loopback the committer is the person who ran
  the server, and that is the only identity there is. When #427 gives a remote caller a
  subject, the record or the commit should carry it.
- **A doubt against a dependency's node.** Refused today. The honest route is an ask to the
  other corpus, which a reading agent cannot write. Whether `doubt` should draft one is left
  for the first corpus that needs it.
- **Volume.** Nothing bounds how many doubts one session raises beyond the cap on open
  branches. A corpus served to many readers may want a bound per branch.
