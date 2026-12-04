# RFC-0078 — A declaration reads its review state from history

- **Status:** Implemented
- **Surface:** `path yidam/cli/src/cmd/review.rs`
- **Track:** I61
- **Relates to:**
  - #1914 (an `.ont.yml` declaration carries no review state, so a description a person
    accepted reads the same as one an agent drafted), whose three questions this answers
  - RFC-0012 (elector identity and attestation). It states what a signature establishes and
    what it does not, and this RFC claims no more. Its registry-derived allowed-signers file
    is how a seat key is told from a person's (§4).
  - RFC-0020 §"Who authored it" (the tool is the author, the person who ran it the
    committer) and §"The commit message" (the `Proposed-from:` trailer). Those are the two
    signals §3 reads, and this RFC is the trailer's first reader.
  - RFC-0072 (an edge declares how many), whose `cardinality` is the precedent for an
    optional key on a `licensed_edges` edge and on the graph report's edge: absent, never
    null.
  - RFC-0071, RFC-0073, RFC-0075 and RFC-0076, the sibling findings of the same comparison.
    RFC-0073 prints a draft for a person to paste, so its drafts enter under a person's
    commit and read as that commit reads.
- **Versioning layers touched:**
  - **CLI.** One derivation over git history (§2 to §4), read by two surfaces. No command,
    flag or lint check is added.
  - **MCP contract.** `licensed_edges` returns `review` on each edge history can speak for.
    That is an added output field, a minor bump from 0.45.0 to 0.46.0 (§5).
  - **Reports.** The graph report's class, property and edge each gain `review` (§5), so
    `report.schema.json` and the editor types generated from it change.
  - **SDKs, parity, class schema, prelude.** None. No `.ont.yml` key is added, so no SDK
    reads anything new and `yidam schema` admits nothing new.
  - **The bump.** Minor for the CLI. A derived repository owes nothing on upgrade (§7).
- **Downstream reference case:**
  - NVIDIA/auto-ontology at `db106c3`, as #1914 cites it. `auto_ontology/server/models.py#L143`
    carries `name_certified` and `description_certified` on a term, and a flag per attribute.
    Search results show the flags. That project's docs say certification changes nothing about
    retrieval and is not a promotion system. This RFC borrows the visible mark and that
    limit. It does not borrow the stored flag (§Alternatives).

## Summary

Each declaration in a class file gets a derived `review: { state, commit }`. `commit` is the
commit that wrote the declaration's present content, and `state` is one of three words about
that commit. `drafted` means a yidam tool authored it. `attested` means a person's key signed
it, as git verifies under the reading clone's own signing configuration. `unattested` means
neither. The field is computed from git history at read time. Nothing is stored in the class
file, so no commit can set it by editing a file.

Two surfaces carry it: each edge `licensed_edges` returns, and each class, property and edge
in the `yidam graph` report. Where history cannot answer, the field is absent.

The mark is narrow on purpose. `attested` says that a holder of key K committed these bytes.
Under one operator whose agent can reach the signing key, it says no more than that. It
changes nothing about retrieval, licensing or lint, and nothing is promoted by it.

## Problem

### An assertion has a standing and a declaration has none

A claim in the corpus is tagged `[verified]`, `[inference]` or `[open]`. A class file holds
names, types and descriptions, and no part of it says whether a person read a description
and agreed with it. `OntologyClass`, `OntologyProperty` and `OntologyEdge` in
`yidam/sdks/rust/src/ontology.rs` have no such field, and neither do `GraphClass`,
`OntProperty` and `OntEdge` in `yidam/cli/src/cmd/graph.rs`.

### Who writes a class file

A person writes it in the bootstrap dialogue, and that was once every case. It is not now:

- `run`, `dispatch`, `gather` and `import` commit what a step, a seat or an importer wrote,
  under an author of their own (`run@yidam`, `dispatch@yidam`, `gather@yidam`,
  `import@yidam`). Nothing keeps a class file out of that set.
- `propose` authors as `propose@yidam` and writes a `Proposed-from:` trailer. Its three acts
  write no class file today. `gather` and `dispatch` write the same trailer.
- An agent in an ordinary session commits under the operator's own git identity, with no
  trailer.

Once merged, a drafted description and a considered one are the same bytes, and neither
surface that shows a declaration says which it is.

### What git already records, and what nothing reports

Git holds the author of every commit, each commit's trailers and each signature. The tree
already reads all three kinds of fact:

- `yidam/cli/src/cmd/lint/history.rs` replays class blobs through history (`change_stream`,
  `read_blobs`, `replay`).
- `yidam/cli/src/cmd/lint/attest.rs` reads `%G?` and `%GS` under an allowed-signers file it
  generates from `electors.md`.
- `yidam/cli/src/git/mod.rs` answers `is_shallow`.

Nothing joins them into an answer about one declaration. `Proposed-from:` is written in
three places and read in none.

### The case against, as #1914 states it

Git knows who wrote a line and which commit merged it, and a sangha resolution records a
decision. A flag in the file can be set by the same agent that wrote the description, and a
mark its subject can write is worth nothing. So if a mark exists, it comes from somewhere an
agent's commit cannot write.

This RFC accepts that argument whole. The gap it leaves is the one #1914 names first: history
holds the answer and no command reports it. The proposal is a report of history and nothing
else.

## Proposal

### 1. What a declaration is

A class file `.yidam/corpus/<class>.ont.yml` holds three kinds of declaration:

| Declaration | Key | Content compared |
|---|---|---|
| The class | the file | `label` and `description`, as a pair |
| A property | its `name` | the whole `properties:` entry |
| An edge | `relationship`, `target` and `direction` | the whole `edges:` entry |

Content is compared as parsed YAML values. Comments, whitespace, the order of keys inside an
entry and the entry's position in its list do not count. An absent `target` or `direction`
is part of the key as an empty string, and so is a missing `name` on a property or a missing
`relationship` on an edge. A key field that is not a string is part of the key as the file
writes it: `target: 42` is `42`, and `target: 0x10` is `0x10`, a different key from `16`. The
class declaration is the pair `label` and `description`.

Two entries of one file that share a key have no single history, so neither carries `review`.
A revision of the file that does not parse holds no declarations. "Parses" is the verdict of
`Class::parse`: a file that `yidam lint` reports as malformed holds none here either.

Identity is the path, as it is for a node in `history.rs`. A class file moved to a new name
is a new file, and its declarations date from the commit that put it there.

### 2. The writer commit

The writer of a declaration is the commit that introduced its present content. It is found
by walking git's simplified history of the one file:

```text
git rev-list --parents --topo-order HEAD -- .yidam/corpus/<class>.ont.yml
```

That is git's default history simplification, with parents rewritten. It lists the commits
that change the file. A merge whose file equals one parent's is left out, and the walk
follows that parent. A merge is kept only when its file differs from every parent's. Each
listed commit's blob is read in one `git cat-file --batch`, as `read_blobs` does.
`--topo-order` lists no parent before its children, so the first commit listed is the tip.

The walk for one declaration starts at the first commit listed, whose file is `HEAD`'s:

1. At commit `C`, take `C`'s parents as that listing rewrites them, in parent order.
2. The declaration passes to the first parent whose file holds a declaration of the same
   key and equal content. Continue from that parent at step 1.
3. When no parent holds it, `C` is the writer. A commit with no parent is the writer of
   whatever reaches it.

A revision in which the key is duplicated holds neither entry, so no parent of the child
holds it and the walk ends there: the child is the writer.

So a commit that edits one property is the writer of that property alone. A commit that
restores an earlier wording is the writer of the restored wording, because the commit before
it held something else.

**Why not `--first-parent`.** On the first-parent line a merge commit is the one commit that
brought a branch's change to the baseline. Every declaration that arrived by merge would
then be written by the merge, and a person's signed merge of a `propose/` branch would read
`attested`. That is the failure #1914 names, produced by the merge strategy `PHASES.md`
prescribes. Under default simplification a merge is the writer only of what the merge itself
changed, which is a conflict a person settled by hand.

**Why not `git blame` or `git log -L`.** Both follow lines. A declaration is a YAML entry,
and a reformat that moves every line changes no declaration.

What each way of landing a tool-drafted declaration gives:

| How it landed, with no edit since | Writer | Reads |
|---|---|---|
| Merge commit, the file untouched on the baseline | the tool's commit: the merge is left out | `drafted` |
| Merge commit, another declaration of the file edited on the baseline | the tool's commit: the merge is kept, and step 2 passes to the branch parent | `drafted` |
| Merge commit, this declaration reworded while settling a conflict | the merge commit | as the merge's author and signature read |
| Fast-forward | the tool's commit | `drafted` |
| Cherry-pick or rebase, signed or not | the new commit, which keeps the author and the message | `drafted` |
| `git commit --amend` by a person, author kept | the amended commit | `drafted` |
| Squash that keeps a single commit's message | the squash commit, which keeps the trailer | `drafted` |
| Squash of several commits, or with the message rewritten | the squash commit | as the squasher's commit reads |

**A squash is accepted, and bounded.** A squash discards the commits the mark is read from
and makes one commit under the squasher's name. The tool's author line is gone. The trailer
survives only when the message does. A squash that loses both reads as the squasher's own
commit: `unattested` when unsigned or signed by a key the clone does not trust, and
`attested` when the squasher's trusted key signed it. That last reading is true in the only
sense `attested` has (§6): a holder of that key committed those bytes. The loss runs toward
`unattested` unless a person signs, and a repository that wants the `drafted` mark kept
lands the branch by one of the rows above it.

When both sides of a merge hold the same content, written twice, step 2 takes the first
parent. That arises only when identical bytes were committed on both sides.

### 3. `drafted`

The writer commit is tool-authored when either holds:

- its author email has the domain `yidam` exactly, as `propose@yidam` and `run@yidam` do;
- its message carries a `Proposed-from:` trailer, read as git reads trailers
  (`%(trailers:key=Proposed-from)`).

The tool signal wins over a signature. `dispatch` tells an operator to land a keyed seat's
proposal with `git cherry-pick -S`, and that signature is a seat's. A signed commit that is
tool-authored is `drafted`.

Either signal can be forged by hand, and forging it only moves a declaration to the weaker
word. Neither can be removed without rewriting the commit, and a rewrite makes a new writer
that is judged on its own author, trailer and signature.

### 4. `attested`, and where a person's allowed signers come from

A writer commit that is not `drafted` is `attested` when both hold:

1. **Git verifies it.** `%G?` is `G` when read with no override: under whatever signing
   configuration the reading clone has. For SSH that is `gpg.ssh.allowedSignersFile`. For
   OpenPGP it is the keyring and its trust. `G` is git's word for a good signature by a key
   that configuration trusts. A good signature by an unknown key is `U`, and reads
   `unattested`.
2. **The signer is not a seat.** The same commit is read a second time under the
   allowed-signers file `attest.rs` generates from `electors.md`, passed as configuration of
   that one read. A commit is a seat's when that read gives `%G?` = `G` and `%GS` names a
   seat principal. The principal check is needed because an OpenPGP signature reads `G`
   under any SSH allowed-signers file, which plays no part in checking it, and an OpenPGP
   signature is a person's. A seat's commit reads `unattested`. This second read happens
   only when the first says `G` and the registry binds a key. When it cannot run, because the
   generated file cannot be written or git refuses, every commit of the first read counts as
   a seat's, so a failed read leaves the state `unattested` and never `attested`.
   The registry is `electors.md` as the working tree holds it: a registry that cannot be
   read, or a row whose key is not a public key, binds nothing and subtracts nothing.

Anything else is `unattested`: no signature, an unknown key, a bad, expired or revoked one,
a seat's key, or a machine with no `ssh-keygen`.

**Why the clone's own configuration is the source.** Three reasons:

- A commit cannot write it. Git configuration is not tracked content, so no merged change
  adds a key to it. That is the property #1914 asks the mark to have.
- It is the verdict the person already sees. `git log --show-signature` and this field agree
  on every commit, because they ask the same question of the same configuration.
- yidam gains no trust root to keep. `electors.md` is a trust root for seats because
  the protocol registers them. No registry of the people who edit a corpus exists, and this
  RFC does not start one.

**What that costs.** The answer depends on the venue. Two clones of one commit can disagree,
and a CI runner with no signing configuration reports no `attested` at all. That is why the
field gates nothing and no lint check reads it. RFC-0012 put its check in the standing lint
because the registry is repository content and answers alike everywhere. This field has the
opposite property and is kept out of every gate.

**A repository with no signing configured.** Every hand edit reads `unattested`, signed or
not. `drafted` still reads `drafted`, since it needs no key. Such a repository gets a
two-way answer, tool-authored or not, which is the first question #1914 asks.

**A configuration that points at a tracked file.** A clone whose
`gpg.ssh.allowedSignersFile` names a file inside the working tree has made its trust root
something a commit can write. yidam reads git's verdict and does not inspect where the file
lives. The operator who chose that owns it.

**Why every seat key is subtracted, a `human` row's too.** A seat key signs positions on
`ma/*`, and RFC-0012 says a key under one operator does not tell seats apart. `Kind` is a
cell the operator types. A person who is also an elector attests a declaration with a key no
seat binds.

### 5. The field, on both surfaces

```json
"review": { "state": "drafted", "commit": "8d35441c0a6b4d0e9d5c2f1a7b3e6c9d0f4a2b18" }
```

`state` is `drafted`, `attested` or `unattested`. `commit` is the writer's full object name,
since an abbreviation's length varies by clone.

The field is absent, and never null, when history cannot say:

- the corpus is not in a git repository;
- the clone is shallow (`is_shallow`), where a boundary commit looks like a root and would
  be named as the writer of everything;
- the clone is partial (a promisor remote is configured), where an older revision's blob
  that cannot be fetched reads as a file that was not there;
- the declaration in the working tree differs from the one at `HEAD`, or the file is
  untracked. No commit wrote those bytes.
- the declaration's key is shared by two entries (§1).

**`licensed_edges`.** The server reads every class's reviews on the first `licensed_edges`
call after a load, from the same class text its classes are built from, and keeps them until
a reload. A commit made while the server runs is not seen until then. `yidam retrieve` loads
a server state per call and never reads them. Each edge the tool returns carries `review` beside `cardinality`:

```json
{
  "class": "concept",
  "declares_edges": true,
  "edges": [
    {
      "relationship": "sources-from",
      "target": "source",
      "direction": "out",
      "description": "The document a concept is drawn from.",
      "review": { "state": "attested", "commit": "5f0c…" }
    }
  ],
  "note": "…"
}
```

The edge's `outputSchema` gains one optional property, an object requiring `state` and
`commit`, both strings. `state` carries no `enum` in the schema: a 2025-06-18 client refuses
a result outside the schema, so the three words are frozen in the tool's `response.notes`
and a later fourth does not stop a client working. The graph report's schema reads `state`
as a plain string for the same reason. The contract moves from 0.45.0 to 0.46.0.
The notes state the limit in §6 in words, so a client that reads only prose does not take
`attested` for approval.

**The graph report.** `GraphClass`, `OntProperty` and `OntEdge` each gain the same optional
field, omitted when absent:

```json
{
  "class": "concept",
  "label": "Concept",
  "description": "An idea the corpus defines.",
  "review": { "state": "unattested", "commit": "2b7e…" },
  "properties": [
    { "name": "status", "type": "string", "description": "…", "required": false,
      "review": { "state": "drafted", "commit": "8d35…" } }
  ],
  "edges": [
    { "relationship": "sources-from", "target": "source", "direction": "out",
      "description": "…", "review": { "state": "attested", "commit": "5f0c…" } }
  ]
}
```

A class's own `review` speaks for its `label` and `description` only. It says nothing about
the properties and edges below it, which carry their own. `report.schema.json` admits the
field in the three places.

The report goldens are staged from `stage.toml` into a real repository, whose commits are
authored `fixture@yidam.test` and unsigned. So the graph golden carries `review` on every
declaration, each one `unattested`, and that reaches the new schema path in a golden. The
commit name is redacted as `first_commit` is, for the reason `report_goldens.rs` gives.
`drafted`, `attested` and the absent cases are held by the unit tests in §7.

The JSON graph report reads the reviews once per run. The text rendering and `neighbors`
print no `review` and do not read them. Both surfaces call one function. The
derivation is not written twice, and its cost is one `rev-list` per class file, one
`cat-file --batch` for every revision, and one or two `log` calls over the writer commits.

### 6. What `attested` means, and what it does not

`attested` means a holder of key K, a key the reading clone trusts and no seat binds,
committed these bytes. That is integrity and nothing else, as RFC-0012 says of a seat's
signature.

It does not mean a person read the description. An operator whose machine signs every
commit, and whose agent commits through that machine, produces `attested` declarations no
person has read. Under one operator whose agent can reach the signing key, the word means
no more than `unattested` does. The mark separates the two only where the key is held
somewhere the agent is not.

`drafted` is the stronger statement of the three, because it rests on what the tools
themselves write and needs no key.

The field changes nothing about retrieval. No tool ranks, filters or withholds by it.
`link-unlicensed` licenses a `drafted` edge exactly as it licenses any other. No state is
promoted to another by any command: the only way a declaration's state moves is that a
different commit becomes its writer.

### 7. Tests and prose

The derivation has unit tests over scratch repositories: one per row of the table in §2, one
per absent case in §5, the tool signal beating a signature, and a seat key reading
`unattested`. A test signs with a key made in the scratch directory and passes the
allowed-signers path as configuration of that repository alone. `licensed_edges` and the
graph report each have a case that reaches the field. The MCP page, the CLI reference and the
release note describe it.

## What this does not touch

- **`get_node`.** It returns a node instance: its content and its links. It returns no
  declaration, so it has no place to carry one's review state. #1914 asks about it, and the
  answer is that the surface that returns declarations to an agent is `licensed_edges`.
- **Lint.** No check reads the field. A venue-dependent answer cannot gate (§4), and a
  warning on every `drafted` declaration would be a debt the day a tool writes its first
  class file.
- **A command.** No `yidam review` exists. Setting the state by command would be a flag
  with a different spelling.
- **Instances.** A node's assertions carry their own standing. This RFC is about class
  files only.
- **The SDKs and the parity suite.** They parse class files, and the class file is
  unchanged.
- **`electors.md` and `elector-signature-unverified`.** The registry is read, through the
  function that already reads it. Its columns and its check are as they were.

## Migration & compatibility

A derived repository owes nothing on upgrade. No authored file changes, no key is required,
and no finding appears. The two surfaces gain an optional field that an existing reader
ignores. A consumer pinned to contract 0.45.0 reads a 0.46.0 answer unchanged, because the
schema only admits one more optional property.

A repository gets `attested` by doing something git already documents: signing commits and
telling its clones which keys to trust. yidam asks for neither.

## Alternatives considered

- **A declared flag in the class file** (`reviewed: true`, or auto-ontology's
  `description_certified`). The agent that writes the description can write the flag in the
  same commit, and #1914 says what that is worth. It would also be a new `.ont.yml` key: an
  SDK reader in three languages, a parity bump, a class-schema change, and a lint check to
  catch a flag left set over a reworded description. The derived field needs none of those
  and cannot go stale, because it is recomputed from the bytes it describes.
- **A tracked allowed-signers file** (`.yidam/signers`), as the trust root for people. It
  answers alike in every venue, which the chosen source does not. A commit can add a key to
  it, so it fails the one property the mark is for.
- **`electors.md` as the trust root for people.** It exists only in collective mode, and its
  keys are seats', which §4 subtracts.
- **`--first-parent`.** See §2.
- **A sangha resolution as the mark.** A resolution records a decision about positions. It
  names no declaration, and most corpora run no sangha.
- **Report only "entered through a `propose/` branch".** Branch names are not history: a
  merged branch is deleted, and a fast-forward leaves no trace of it. The author and the
  trailer are in the commit, where a deleted branch does not take them.
- **Do nothing.** History holds the answer, and a reader runs `git log` per declaration to
  get it. No agent calling `licensed_edges` does that.

## Open questions

1. **Does a `Co-authored-by:` trailer with a `@yidam` address count as the tool signal?**
   Some hosts add one to a squash for each squashed author, which would keep `drafted`
   across the last row of §2's table. No. The signals are the author and `Proposed-from:`,
   and a third is cheap to add once a corpus shows the loss.
2. **Does an absent field say why it is absent?** A reader cannot tell a shallow clone from
   an uncommitted edit. No reason is carried. The four cases in §5 are each visible to the
   person at the clone, and a reason code is a second closed set to version.
3. **Does a `human` seat's key attest?** No (§4).
4. **Is the derivation cached?** The server computes it on the first `licensed_edges` call after
   each load, and the JSON graph report once per run. Nothing is kept across loads.
