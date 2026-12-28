# RFC-0103 — A person reads claims against their sources (`yidam-edit`)

- **Status:** Draft
- **Surface:** `path yidam/editors/web/src/pages/claims.astro`, `path yidam/editors/web/src/pages/api/act/doubt.ts`
- **Track:** I86
- **Relates to:**
  - RFC-0030 (`yidam-edit`). This adds a page to it, and one act route. Its rules hold: it computes no
    verdict and saves no file.
  - RFC-0016, whose line between affordances and verdicts decides which half of this is in Rust.
  - RFC-0088 (`doubt`). It is where a claim that fails goes. §4 gives the tool its first caller that is
    a person.
  - RFC-0029 (the write tier). The new route reaches `doubt` through it, and not beside it.
  - RFC-0018, whose `query --between a..b` names the range §1 takes.
  - RFC-0091 (a claim may rest on a decision record). §2 lists those with the sources.
  - RFC-0078, which keeps attribution, signature and review as three facts and records no review. This
    records none either.
- **Versioning layers touched:**
  - **The bump.** None while this is a Draft. Minor for the CLI and for `yidam-edit`, when built.
  - **CLI.** `claims` gains `--between`. No new command.
  - **Reports and MCP contract.** Each claim gains `reading_order` (§2) and `occurrence` (§3), with a
    hash for its node and for each entry listed. The `claims` answer names the commit it read. `doubt` gains
    one optional argument, `read_at` (§4). All are additions, so a minor bump of the contract.
  - **Tooling (Layer 4).** `yidam-edit` gains a page and a route.
  - **Prelude, template, class schema, node files, lint, bundle, SDK parity functions.** None.
- **Downstream reference case:**
  - Two unpublished corpora whose claims were audited in December 2026, called A and B here. The kit
    that ran the audit is not in this repository, so its counts cannot be checked from here.

## Summary

A `[verified]` tag says a source was read and says this. Nothing in yidam helps a person check that. This
RFC puts the claim, the text around it and its likeliest sources on one page of `yidam-edit`. A person can
walk the claims a branch adds before merging it.

A claim that does not hold becomes a `doubt`: an `open:` commit on a proposal branch, by the tool that
exists for it. A claim that holds leaves no mark in the corpus.

## Problem

### Nobody read the claims

The audit drew 80 `[verified]` claims from each of two corpora. It planned for a person to rule on the
doubtful ones and on a few checks. In both, **no person ruled on any claim.** Agents supplied every ruling.

Corpus B shows why. 23 claims needed a ruling. The operator was given a Markdown file to edit.
To rule on one, they had to open the node, find the claim in it, work out which cited source it came
from, open that and find the passage. They had an agent do it.

That is two corpora and one operator. It shows that this route was not used. It does not show that a better
one would be.

### What exists does not meet

| Step | What yidam has | What is missing |
|---|---|---|
| Which claims? | `yidam claims` lists them by node, class and standing | Which ones a range added. `diff` counts those and does not name them |
| Which source? | `claims` gives every catalog entry the node cites, the same list for each claim | Which to open first, and the computed files a claim rests on |
| Read it in place | `yidam-edit` has a page for each node | The page shows no claim beside its source |
| It does not hold | `doubt` records a reader's words on the node | Only an agent can reach it, over MCP |

The second gap can hide the source altogether. One claim drawn from corpus B cites another node, and that
node cites the paper. The claim's own `sources` lists three entries, and the paper is not among them. It had
32 candidates once linked nodes were followed.

### A tool was built beside the toolchain

After that audit, its kit gained a local page that does this. No audit has used the page yet. It runs its
own server, reads node files with its own regular expressions and has its own styles. It showed the shape.
It should not be a second editor.

## Proposal

### 1. The claims a range added

```
yidam claims --between main..HEAD --standing verified
```

It lists each claim that `HEAD` makes and `main` did not. Claims are paired by their text within a node, as
`yidam diff` pairs them when it counts. So a reworded claim is a new claim, which is right here: nobody has
read the new words. A claim whose tag moved to `[verified]` is listed too.

**The range must end at `HEAD`, with nothing uncommitted under `.yidam/`.** Otherwise the command refuses and says
which of the two failed. The claims could be read from any commit's tree, but the node text, the linked nodes, the
catalog and the decision records are read from the checkout. A range that ended earlier would set an old claim beside
today's sources. This covers the use it is for, which is reading a branch before it is merged. Open question 6 is
about ranges that end elsewhere.

It takes the other filters `claims` has. It reads the start of the range by its tree and touches no checkout. The
report names the two commits it read.

It is a flag of the command and not an argument of the MCP tool. A server holds one snapshot, and the reader
this is for has a checkout.

### 2. Which source to open first

Each claim gains `reading_order`, a list of what to open, likeliest first:

```json
"reading_order": [
  { "path": ".yidam/catalog/a-2020-field-study.md", "via": "concept/a-linked-node" },
  { "path": ".yidam/computed/a-count.yml", "via": null },
  { "path": ".yidam/catalog/a-2017-manual.md", "via": null }
]
```

`via` names the linked node that cites the source, when the claim's own node does not. A decision record the
claim rests on is listed by its own path. `sources` and `decisions` do not change.

It lists three kinds of thing: catalog entries, decision records, and files in `.yidam/computed/` that the node
links to. `claims` serves no computed file today. In corpus A's audit, 16 of 80 claims were checked against one.

**The order is distance, and nothing else.**

- **For a statement:** citations inside the claim, then the next one after it, then the last one before it, and so on
  outwards.
- **Where the nearest citation is another node,** the catalog entries that node cites take its place.
- **For a claim that is an edge:** what the claim's own node cites, as written, then what the target cites.

**It is a reading order and not a finding.** It does not say that a source supports a claim. No check reads
it, and nothing fails on it.

**Measured on two corpora.** Each row counts how often the source the audit used comes first. It covers claims with a
catalog source and more than one candidate. Sources a rule does not list itself come last, by name.

| Order | Corpus A, 41 claims | Corpus B, 17 claims |
|---|---:|---:|
| Today's, which is by name | 17 | 2 |
| This one, without computed files | 36 | 6 |
| This one | 32 | 6 |

Computed files push four of A's catalog sources out of first place. In return, 15 of the 16 claims that rest on a
computed file have it first. Today none of the 16 can. Over all 74 of A's claims with a source to find, the right one
comes first for 64, against 34 today.

**What this does not show:**

- **The rule was chosen after seeing these numbers.** The version first proposed here also moved up entries that share
  the claim's names and numbers, and put an edge's target first. That version was fixed before corpus A was read. It
  got 29 of A's 41, and passed the bar this RFC had set. The names and numbers were tuned on B, where they gave 12 of
  17, and did not help on A. The edge rule rests on ten edge claims in A and one in B, and it gets B's wrong.
- **On corpus A the gain comes from one author.** 29 of the 41 claims rest on an author whose name sorts late, which
  today's order puts last. On the other 12, today's order gets 8 and this one gets 7, or 9 without computed files.
- **The sources come from an agent's audit.** No person has confirmed them.

So the rule is fixed as of 2026-12-28, and corpus C tests it unchanged (Roadmap).

This belongs in the CLI because it reads the corpus. RFC-0016 keeps that out of the browser, and
`yidam-edit` has a test that says so.

### 3. The page

`/claims` in `yidam-edit` has two views of one list.

**The list.** Claims, filtered by standing, class, node or range. It shows the first source for each. Every
node page links to its own claims.

**One at a time.** The claim stays at the top. Below is its node's text, with the claim marked. Beside it are
the sources in reading order, each with the addresses its catalog entry records. A computed file is shown by its
path. At the foot are six answers, on keys 1 to 6:

| Answer | Meaning |
|---|---|
| `held` | A listed source states it |
| `overstated` | The source says something weaker or narrower |
| `wrong` | The source says otherwise |
| `unsupported` | No listed source says it |
| `unreadable` | The reader could not get to the text |
| `not-a-claim` | It is about a tag, or was cut in the wrong place |

**These are the reader's words, and yidam draws nothing from them.** So the page still computes no verdict.

If the page cannot find the claim in the node's text, it says so and marks nothing.

The page keeps the commit its claims were read at. If a later read names another commit, it asks for a reload and
does not mix the two. Where `.yidam/` held uncommitted changes, the answer names no commit, because no commit holds
what was read.

**Where the answers are kept.** In the browser, for that corpus. A reload keeps them. The page can
export them as a file and read one back, both by the browser's own controls. The server never sees them, so
RFC-0030's rule that this surface saves nothing holds without an exception.

**What an answer belongs to.** Not the range, because `main..HEAD` moves. It belongs to one claim in one text:

- the corpus, by its root;
- the node, and a hash of its text;
- the claim's scope, its property or edge, and its words, which are what `yidam diff` pairs by;
- `occurrence`, which counts the claims in a node that are the same in all of those.
The CLI supplies `occurrence` and the hashes, so the page works out none of them.

The answer also records the commit it was given at, and a hash of each source entry that was listed. The commit is
for a reader and is not part of the key. An unrelated commit would otherwise discard every answer.

An answer whose node or listed entries have changed is **stale**. The page shows it as stale, leaves it out of the
counts and asks again. An imported answer is held to the same rule. One that matches no claim is listed as unmatched.
The page never picks the nearest.

Where a range adds a second copy of a sentence, nothing says which copy is new. Both are listed.

### 4. A claim that does not hold

For `overstated`, `wrong` and `unsupported` the page offers one more step: **File a doubt**. It opens a line of
text that starts with the claim and the answer. The person finishes it and presses the button. Nothing is
filed without that press.

**The first words must be ones `doubt` accepts.** It refuses an evidence tag, a markdown link and a bare URL, since
each would count as the node's own. A cited claim often holds one. So the page leaves out the tag, keeps a link's
words without its target, and puts a URL in a code span. It then cuts the claim to leave room for the reader. If the
tool still refuses, the page shows its reason and keeps the draft as typed.

The page calls the `doubt` tool as it calls `propose` today, through `yidam serve --mcp`. So everything
RFC-0088 decided still applies:

- The record says that a reader said these words about this node at this commit, and no more.
- It lands on `propose/doubt/<head>`. A person merges it or does not.
- The claim keeps its tag. Moving it is a judgement, and a person makes it in a commit of their own.
- A corpus that has not declared `[serve] act` does not get it. The page then shows the server's reason, and
  the line to copy.

**A doubt is tied to what the reader saw.** Today the tool compares the node at `HEAD` with the text its server read at
startup. `yidam-edit` starts a server for each write, so that check cannot see a change made since the page loaded.

`doubt` gains `read_at`, the commit the page's claims were read at. The tool refuses when the node, or any entry in the
reading order of its claims, differs between that commit and `HEAD`. It also refuses a commit it cannot find. The page
then keeps the draft and offers to reload.

It does not ask for the same commit. An agent may be landing work in the same checkout, and an unrelated commit does
not change what was read. The argument is optional, so a caller without it gets today's check. The page always sends it,
and offers no doubt when its claims name no commit.

**This amends two rules of `yidam-edit`.** Its act layer sends `propose` and `cycle` only, and `dry_run` is the
only argument it can send. It would now also send `doubt`, with a node, `read_at` and the reader's line. The line travels
as plain text and the other two in the query, so the rule that no request body is parsed as JSON stays. `force`
still has no way in.

RFC-0088 declined a `yidam doubt` command, because a person with a checkout can write the commit. That
stands. A person reading in a browser is the caller it did not have in view.

### 5. A claim that holds

**It leaves nothing in the corpus.** A stored "reviewed" mark goes stale when the sentence changes, or the
source does. It would also be read as a higher standing than `[verified]`, and there is none.

A count is still worth having, and the export gives one. A corpus that wants to keep it can commit a
record that covers a drawn sample and names what was read. That is the right size for a lasting statement.

### 6. Another reader's answers

The audit has an agent read every claim first. The person must rule before seeing what it said.

So the exported file is also a way in. It may name the claims to walk and carry another reader's answer for
each. The page shows that answer only after the person has given theirs, or asked for it. The export records
which, and the first answer as well as the last.

**This hides the answer from a glance. It does not hide it from someone who looks**, because the file is on
their disk.

The draw, the arms and the key stay in the audit's kit. They belong to an experiment.

## What this does not touch

- **Lint.** No check reads `reading_order`, an answer or a doubt.
- **The evidence tags.** Three, meaning what they did.
- **Agents.** The page is for a person. An agent has `claims` and `doubt`, and gains the two output fields and `read_at`.
- **The sources.** The page links to an address. It fetches nothing and stores nothing. A corpus that keeps a
  source in a vault is open question 3.
- **Merging.** Reading a branch's claims is not a gate on landing it.

## Migration & compatibility

Additive. A corpus changes nothing.

`yidam-edit` runs the binary the corpus pins, which may be older than the page. Without `reading_order` the
page shows `sources` as they come, and says that they are in no order. Without `--between` it hides the range
filter and says which version has it. Without `occurrence` it keeps no answer for a repeated claim. Without `read_at`
it offers no doubt.

## Alternatives considered

- **Keep the audit kit's page.** It works today. It would be a second local server, a second reader of node files and a
  second set of styles, used in one experiment.
- **A page inside the binary.** RFC-0030 was first written that way and reversed it. Its reasons apply.
- **The VS Code extension.** It already colours the tags. But its reader has an editor open, and the person
  this is for may not. `reading_order` would serve it later.
- **Save the answers in the corpus.** §5 gives the reason against. It would also be the first file
  `yidam-edit` writes.
- **Send every answer as a commit.** 23 commits that say a claim is fine would bury the one that says it is not.
- **Work out the source in the browser.** Simplest to build, and it breaks the boundary RFC-0030 tests for.
- **Ask authors to bind each claim to its source.** The best answer if people wrote that way. RFC-0057 measured
  it: 7.7% of `[verified]` tags cite a catalog entry in their own sentence. It added no claim shape for that
  reason, and this keeps to that.

## Roadmap

Each phase is useful if the next is never built.

1. **`claims --between`, and `reading_order` behind a test.** `--between` can ship at once. `reading_order` waits for
   corpus C, because a field is hard to take back once it is in the contract. Run the rule in §2 unchanged on C's
   claims that have more than one candidate, and list the expected sources before computing either order. It ships if it
   puts the source used first for at least one claim in five more than today's order does, and does no worse than today's
   once the claims on C's most used source are left out. Report the claims that rest on computed files apart. If it
   fails, the same list ships sorted by name, and says so.
2. **The audit of corpus C.** A gate, not a build. A person is given the audit kit's page. If they rule on the claims
   themselves, go on. If they hand them to an agent, stop here.
3. **The Claims page.** The list and the one-at-a-time view, with answers kept in the browser, keyed as §3 says. Tests
   include a repeated sentence, a changed node and a changed source entry.
4. **File a doubt.** `read_at` ships with it. Tests include a claim that holds a link, a refusal that keeps the draft, a
   branch switched after the page loaded, and an unrelated commit that must not refuse.
5. **Another reader's answers.** Then the kit's own page can be deleted.

The audit of corpus C needs nothing built here. The kit's page covers it.

## Falsifier

- A person given the kit's page for corpus C still hands the claims to an agent. Then the page was not what was
  missing, and phases 3 to 5 are not built.
- Doubts are filed and never answered. Then the queue is where the work stops, and this feeds it.
- People walk a branch's claims and mark every one `held` in seconds. Then the page makes a glance look like a
  reading.

The first can be tested before anything here is built.

## Open questions

1. **Should `--between` also list the claims a range removed?** A dropped claim has no source to read.
   Recommended: no. `diff` counts them.
2. **Does the export need a report schema?** The kit would read it, and so would an audit record. Recommended:
   yes, from phase 5, and nothing before.
3. **Should the page open a vaulted copy of a source?** It is the copy the author read, where a web address may
   have moved. It would mean serving files, which `yidam-edit` does not do.
4. **Should a claim in a dependency be walkable?** `doubt` takes no dependency's node. Recommended: not at first.
5. **Is a doubt too weak for `wrong`?** The person has read the source and knows. But the correction needs the
   right words and often a new source, and that is a phase. Recommended: a doubt, for now.
6. **Should a range be able to end before `HEAD`?** Then the node text, linked nodes, catalog and decision records must
   all come from that commit's tree. `query --at` reads nodes that way, and the catalog would need the same.
   Recommended: no, until someone needs to review work already merged.
