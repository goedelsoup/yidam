# The MCP contract

One tool and resource surface, three servers. This directory is what they conform to.

`tools.json` is the frozen list — names, tiers, input schemas, and output schemas. It is the **only** place
the list lives: the Rust E2E test reads it rather than restating it, and any other server's
harness does the same. Before this, the Rust list was frozen in a test, the TypeScript list
in a README, and a third implementation had drifted so far that **one tool name was shared
across two servers** out of five capabilities.

## Tiers

| Tier | Meaning |
|---|---|
| `core` | Every server MUST back it. |
| a capability name | Backed **iff** the server declares that capability true. |

Optional is not the same as absent. A server that cannot walk the graph declares
`"graph": false` — an explicit, testable statement rather than a hole an agent discovers
through a tool-not-found error. The capability flag and the tool list must agree, and the
harness checks that they do.

**And an unbacked tool must refuse, not merely go unlisted (contract 0.11.1).** Omitting it
from `tools/list` and dispatching it anyway re-opens that hole from the other side: this
server did exactly that, answering `query` on a corpus it had just told the caller it has no
ontology for — with `class-unpopulated`, the one diagnosis the contract names as a MUST NOT,
from a tool it had said it does not serve. The refusal is an MCP tool error (`isError: true`)
whose text begins **`capability-not-supported`**, and that token is frozen: `unknown-tool` is
a different repair, and a caller told it goes hunting for a spelling mistake in a name
`tools.json` froze.

The rule was unenforceable until a corpus existed on which some tier goes unbacked. Against
`corpus/` this server backs every tier there is a tool for, so the check could not fail.

## The capability block

`initialize` returns MCP's own `capabilities` object with a `yidam` block inside it:

```json
"capabilities": {
  "tools": {}, "resources": {}, "prompts": {},
  "yidam": {
    "contract": "0.72.0",
    "corpus": {
      "domain": "streamflow",
      "commit": "a1b2c3d",
      "nodes": 8, "skills": 1, "decisions": 2,
      "indexed_commit": null, "index_source": null, "stale": false
    },
    "retrieve": { "vector": false, "reason": "no_index" },
    "graph": true, "ontology": true, "dependencies": true,
    "phases": false, "sangha": false, "act": false, "sources": false,
    "resources": true, "profile": null, "tools": null
  }
}
```

`corpus` answers *which corpus is this*, which every other key here does not (contract
0.13.0). It was a startup banner on stderr — readable by a client that spawned the server as
a subprocess, and invisible to one reached over HTTP, which is on another machine. `nodes: 0`
is the tell for a server that found the wrong directory and is answering every tool with
nothing; from the client side that is otherwise indistinguishable from an empty corpus.

`stale` has three states and the third is required. `true` when the index was built at another
commit; `false` when it was not, which covers *current* and *no index alike* — `indexed_commit`
tells those apart; **`null` when the server cannot tell**, which is the honest answer from a
projected mirror with no working git repository. Null rather than absent, so a client never has
to distinguish "not stale" from "a server too old to say".

`retrieve.vector` is not a capability tier — `retrieve` is core either way. It says whether
the vector index is loaded, which is the same fact `degraded` reports per call. A server that
declares `vector: false` is promising every `retrieve` will come back `degraded: true`, with
the `reason` it names here. `reason` is null exactly when `vector` is true.

## Bumping the contract

The version names a document, and `CONTRACT_SHA` is where the name is bound to it: one
`<version>  sha256:<digest>` record per version, in ship order, appended and never edited. The
digest is of `tools.json` with its own `contract` field removed — keys sorted, whitespace
dropped — so reformatting the file is free and rewording a sentence in it is not.

That asymmetry is the point. Before the ledger, four places carried the version and were held
only to *each other*: two branches could each add a tool, each ship the number already there,
and every gate stay green on both and on the merge (#940). A number written here is taken, so
the second branch has to append a line for a version the file already records — which is a
conflict in one file at merge rather than two contracts sharing a name.

The digest covers the whole document, prose included, because that is where this contract keeps
most of its substance: of 25 bumps, 11 changed no structured field at all. A digest over names,
tiers and schemas would have been silent on the one that specified what an ordering does when
two dates disagree about precision, which lives in two paragraphs of `notes`.

A bump therefore edits five things, and `yidam/cli/tests/gates/mcp_contract_digest.rs` prints the
list with the line to append whenever they disagree:

1. `tools.json` — the `contract` field. The live one: `serve --mcp` compiles it in.
2. `VERSION`.
3. this file's capability block, which is the first thing an implementer copies.
4. `docs/mcp-server.md`'s handshake example.
5. `CONTRACT_SHA` — append the new version and the digest of the document you just changed.

Only the last is load-bearing against reuse; the first four are copies, and a copy agreeing
with a copy is what #940 was about.

Which number to take is the table under *The MCP contract* in [`VERSIONING.md`](../../../../VERSIONING.md),
and `yidam/cli/tests/gates/mcp_contract_bump.rs` holds the part of it that structure can show. A
major is a call that worked and now fails, or a result a client would mis-read; below 1.0.0
that change takes the minor.

## An argument a tool does not declare is refused (contract 0.41.0)

Every `inputSchema` says `additionalProperties: false`. A client that validates a call against
the schema refuses `{"query": "graph", "kk": 1}` before sending it, and a server refuses it too:
a tool error (`isError: true`) naming the argument and the tool and listing what the tool takes,
`invalid-argument: kk is not an argument of retrieve, which takes class, corpora, k, query, text, where`.
The name is refused whatever its value, `null` included, and before the tool reads or writes
anything.

Until 0.41.0 such a name was read as absent (#1689). A misspelt `k` answered with the default
five results, which is a wrong answer that looks like a right one. A call that now fails used to
succeed, so this moved the minor version: below 1.0 the minor is the breaking position, as at
0.15.0 and 0.39.0.

Only top-level names are checked. No tool declares an argument of type `object`, and the Rust
server's unit tests fail if one is added before the check looks inside it.

## The codes a client branches on (contract 0.15.0)

`query`'s `rejected.code` set is frozen and this file says, in as many words, that a client
branches on it. Until 0.15.0 it froze names no server has ever answered with.

| the reference server emits | 0.14.0 froze |
|---|---|
| `undeclared-property` | `unknown-property` |
| `unlicensed-hop` | `unlicensed-edge` |
| `unsatisfiable-predicate` | *(nothing)* |
| `anchor-across` | *(described, never enumerated)* |
| — | `edge-target-class` |

All three departing names are **lint check ids**. They are what `yidam lint` reports about a
corpus *file*, borrowed into a vocabulary that is about a rejected *step*, and one string
cannot mean both. `edge-target-class` is not even a near miss: a declared relationship toward
the wrong class is rejected `unlicensed-hop`, so no query path ever reached it.

The list moved to the server's names rather than the other way. That is a change to a frozen
set, and it removes nothing a conforming server could produce — a client that implemented
`unknown-property` held a branch that could not be taken, which is the same defect as a
missing one, arriving from the side nobody inspects. The near misses are why it lasted nine
contract versions: `unknown-property` and `undeclared-property` read as the same thing to a
person and as different strings to a `match`, so the `else` arm — usually *unknown rejection*
— is where a misspelled property name arrived.

`anchor-at-revision` and `history-unreadable` are **not** frozen, and a server MUST NOT
answer with them. Both are about a revision, and no MCP call supplies one: `at` is null for a
server answering about its loaded corpus.

**The enumeration in `tools.json` is read mechanically.** It stays in the `notes` paragraph,
because a structured field beside the sentence would be a second freeze of one list — the
failure this file's own description names. So the sentence beginning *the codes are the
contract's own (* is load-bearing: a gate extracts the names from that parenthesis and
compares them, in both directions, against what the CLI emits. Reword that clause and the
gate says so.

## An ordering is `date`-only (contract 0.16.0)

`<`, `<=`, `>` and `>=` arrived on the query language for `type: date` properties, and
**`unordered-property` is the refusal everywhere else**. The declared types were `string`,
`text`, `date`, `ref` and `claim`, with no numeric among them — an ordering that fell back to
comparing text would be correct on `date` and a trap on the rest, ranking `10` before `9` and
saying nothing about having done so. 0.25.0 widened the licence to `number`, below, and the
refusal stands everywhere else. A plausible ordering of the wrong thing is worse than a
refusal, and from outside it is indistinguishable from a right one.

Two consequences for a conforming server:

- **`unordered-property` joins the frozen set**, carrying the step, the property's declared
  type, and the operators that *are* defined on it.
- **`*` narrows by what its predicate can be asked, not by which classes declare the
  property.** A class declaring `began` as `type: string` declares it and still cannot be
  asked `began < 1900`. The `notes` sentence describing the `narrowed` diagnostic said
  *declaring a property* until 0.16.0 and was false about the one class it named.

## Comparing two dates (contract 0.17.0)

0.16.0 froze the refusal and left the comparison itself unstated, which is half a
specification: a server could refuse the right queries and answer the right ones differently.
`corpus-dated/` is the fixture on which the difference is visible — no property in `corpus/`
is `type: date`, so a server can implement no ordering at all, or implement one as a
comparison of text, and pass every case beside it.

**An ordering compares at the precision the two sides share.** A corpus writes a date to
whatever precision it knows, and both `began: "1893"` and `began: "1893-04-01"` are legal —
71 year-only values in one corpus #725 measured. So the comparison drops both sides to the
coarser: `began >= 1893-06-01` **returns** a row that knows only `1893`. As text it does not,
and a lexical server answers zero rows where a conforming one answers one. That shortfall is
the dangerous kind: fewer rows reads as a corpus with less in it, not as a query answered
wrongly.

**This is not `=`'s rule, and the divergence is deliberate.** `=` compares at the precision
the *query* wrote, so `began=1893-04-01` does not match `began: 1893`. An equality asked more
precisely than the corpus knows is genuinely unanswerable; an ordering usually is not, since
1893 falls before or after any day in 1900 whichever day it was. The consequence to know:
where the corpus is coarser than the query, `<=` and `>=` can both hold for a value `=`
rejects. `tenure/partial.yml` is in all three.

**Absence takes two forms and they are not spellings of each other.** An absent property
satisfies no operator, `!=` included — three-valued logic everywhere would make `!=` mean two
things depending on the corpus. `prop?` tests the node's shape and takes no operand; the
`prop>?value` affix widens one comparison to admit the absent, and it is the half of *began
on or before it, ended after it or absent* that no conjunction of `=`, `!=` and `~` can
express. Eleven classes across six measured corpora are shaped that way.

A malformed stored value orders against nothing. The type is checked on write and the check
reports rather than gates, so a query has to survive meeting one; guessing an answer for it
would be the undercount's louder twin.

## An ordering on a number is numeric (contract 0.25.0)

`type: number` arrived (RFC-0040), and it is the second declared type with an order. It is
also the one on which a lexical implementation is **visible**: a fixed-width date orders the
same as text and as a value, so a server comparing text passes every case over
`corpus-dated/`. `10 > 9` holds as numbers and fails as text, and `corpus-measured/` is the
fixture that tells the two apart — three reaches measuring 10, 9 and 7, where
`length_km>9` **must** return the 10.

**The comparison is exact and there is no precision rule.** `1893` denotes an interval,
which is why dates have one; `7` and `7.0` denote the same point, which is why numbers do
not. So `=` on a `number` compares numerically too — `length_km=7.0` matches a stored `7` —
and `<`, `=` and `>` stay trichotomous, where on a `date` `=` keeps the rule in the section
above. `!=` is `=`'s complement on the same reading, and `~` stays textual on every type.

**A unit is a fact about the column, not the cell.** It is declared once beside the type as
`unit: km`, the instances carry bare numbers, and the compiled class schema publishes it as
`x-yidam-unit` — an annotation like `x-yidam-edges` that an editor can show and no validator
treats as a constraint. The operand is bare too: `length_km>9`, never `length_km>9km`. A
corpus that writes the number quoted has written text, and `property-type` says so; a stored
value that is not a number orders against nothing, as a malformed date does.

## A predicate over the row's typed properties (contract 0.26.0)

`retrieve` gains `where` (RFC-0041): the text inside a `query` step's `[...]`, verbatim, and
nothing of its own. A server parses it with the query grammar, typechecks it with the query
rules over one synthetic step — the caller's `class` or `*`, no anchor — and evaluates it
with the query comparison, so the rows it admits are exactly the rows the same predicate
returns from `query`, ranked. Two cases over `corpus-dated/` hold the two readings of the
canonical interval: `ended>?1893` admits a holding with no `ended`, `ended>1893` never does.
One over `corpus-measured/` is where a server that stored the column as text is visible.

Four consequences for a conforming server:

- **It runs before the `k` cut.** `k` counts rows the caller asked for; three rows admitted
  and `k: 5` is three rows.
- **The rejections are `query`'s.** `rejected.code` carries `parse`, `undeclared-property`,
  `unordered-property` or `unsatisfiable-predicate` for a `where` that cannot be asked, and
  no `step`. Two are this tool's own and are about the index, not the text:
  `where-unindexed` for a local index that predates the column, naming the re-index, and
  `where-remote` for a server backed by a remote index, which carries no properties.
- **Keyword search answers it.** The fixtures carry no index, so every case here runs on the
  keyword arm, which reads the node the query evaluator reads. A server that answers a
  `where` only over a vector index fails all of them.
- **`predicate-unsatisfied` joins the absence codes.** The predicate parsed, typechecked and
  refused every one of `instances` candidates. It is evidence about the values, and it is
  reported only when at least one candidate was evaluated.

## A declaration may be conditional, and then a withheld tier says why (contract 0.32.0)

`act` could be declared only unconditionally, and a server that could not satisfy its clauses
refused to start (#1444). A corpus may now declare the tier *where its clauses hold*. Where one
fails, the server serves the read tiers and declares `act: false`.

- **The refusal says which clause failed.** A call to an `act` tool is refused
  `capability-not-supported` as before. Its message adds the failed clause and its remedy.
- **The handshake does not distinguish the two.** The tier is absent either way, and the reason
  is in the refusal.
- **An unconditional declaration is unchanged.** It still refuses to start.

## `cycle` names a command where running it is the act (contract 0.31.0)

Every act `cycle` returns now says who performs it (#1442). Each `next` item, and each clock
naming a remedy, carries `kind`: `tool` or `person`. A `tool` act carries `argv`, and running
it from the envelope's `root` is the act. A `next` item also carries `targets`, naming what the
act is about.

- **A missing `kind` is `person`.** An older server sends none.
- **A `person` act has no `argv`.** A command that only lists work is a person's act.
- **`stale_steps` is now stated.** It shipped at 0.30.0 with `stale_steps_unread`, unmentioned.

## A location pinned to the version a pin read named (contract 0.30.0)

Some identifiers name whatever the publisher holds today: a branch, an article title, a bare
`wayback:<url>` (#1343). A pack pins such a scheme with a read that answers the version the
identifier names now. `resolve_source` asks it once, and returns the pinned form the scheme's
pattern admits as the location's `identifier`: a commit SHA, a revision id, a capture
timestamp. The `identifier` at the top of the answer stays the one asked.

- **A pin read counts as asking.** `answered` is `network` or `fixture` for it.
- **A read answering no version the pattern admits is a refusal.** The answer names the value
  read, and returns no location.

## A location pinned to the file a page listed (contract 0.29.0)

A pack can resolve a scheme through a page that lists its files: an HTML listing, or a DCAT-US
`data.json` (#1342). No template reaches such a file, so `resolve_source` reads the page, picks
one file, and returns `scheme:local-id@<pin>` as the location's `identifier`. The `identifier`
at the top of the answer stays the one asked.

- **A page read counts as asking.** `answered` is `network` or `fixture` for the page read
  alone. A scheme read off a page carries no describe, so the page is the only thing asked.
- **A page that names no file to pick is a refusal.** The answer says what the page listed and
  how to narrow `match`, and returns no location.

## Asking a source pack, without adding (contract 0.28.0)

`search_sources` and `resolve_source` are the read half of `yidam source` (RFC-0048 §8, #1319).
The first is `source search`: the identifiers a pack's search endpoint answers for a name. The
second is `source add --dry-run`: the frontmatter and body the command would write, the path it
would write them to, and the catalog entry that already holds the identifier, if one does.
Adding stays a CLI commit. There is no write tool.

They sit at the **`sources` tier**, backed exactly when the corpus enables a pack. That is a
fact about the corpus, like `dependencies`, and not a permission, like `act`.

Three consequences for a conforming server:

- **`answered` is the offline marker.** A corpus declaring `[serve] offline_sources = true`
  answers from its packs' recorded fixtures and asks no publisher. Every answer says which it
  gave: `network`, `fixture`, or null where nothing was asked. This settles RFC-0048's open
  question 1. A list that came from a fixture and does not say so is a list an agent treats as
  current.
- **`needs` and `unmet` describe the server's environment.** A contact address or a token the
  pack requires has to be set where the server runs. The caller cannot supply it, and the
  answer names the variable and never its value.
- **What a describe fills varies with the build.** A summary, a location after `then`, and the
  draft's name need `source-transforms`. A build without it says so once, in `undescribed`, and
  the cases assert only what holds in both builds.

## The paths between two nodes (contract 0.27.0)

`paths` is `yidam query --paths` as a tool (#1225). An agent holding two node ids could call
`neighbors` and guess, or call `query` with a path it already had to know. It now asks for the
paths, and each one comes back as `query` text with the target in its answer.

It is a tool of its own rather than a `paths` argument on `query`. The CLI chose a flag because
the command already owned the language. On this surface the flag would forbid four of `query`'s
other inputs (`query`, `select`, `anchor_k`, `across`), and a schema whose arguments exclude each
other in pairs is a schema a client gets wrong.

Four consequences for a conforming server:

- **Every path returned has been run.** A candidate `query` refuses goes to `withheld[]` with
  `query`'s own code. One that runs and misses the target goes there with a null `code`, and is
  the server's defect. `cases/paths/` holds a path in each direction, because a search that
  follows only outbound links finds nothing from the far end of the fixture's chain.
- **`unknown-node` is frozen here and not on `query`.** It is the only code `rejected` carries
  on this tool, and `query` takes no node id, so freezing it there would add a branch no call
  reaches. `serve::tools` reads each tool's set out of its own notes and compares both.
- **Ids are taken in the forms `neighbors` takes.** With or without `.yml`, with or without the
  corpus directory in front. Answers carry the `query` form, `class/name.yml`. The smaller
  contract was considered: an agent paraphrases ids, and one rejected for a `.yml` it was handed
  by `query` itself has learned nothing about the corpus.
- **No `across`.** A hop never crosses corpora, so neither does a path, and an installed
  dependency's node is `unknown-node`. `only_query_spans_the_dependency_set` already holds that.

## The other closed set (contract 0.18.0)

`query` carries three closed vocabularies. Until 0.18.0 two of them were frozen by name here
and one was not:

| field | before | now |
|---|---|---|
| `rejected.code` | enumerated, compared | unchanged |
| `absence.code` | enumerated, reached by cases | unchanged |
| `diagnostics[].code` | **described in prose, enumerated nowhere** | enumerated, compared |
| `diagnostics[].level` | **shape stated, values not** | `warn` or `info`, compared |

`Diagnostic::code` in the CLI said *from a closed set, so a client can branch without
matching prose* the whole time. The set was closed nowhere a client could read: three of the
five codes were named in no document at all, and the two the contract did describe were
described in English without the string a `match` would need.

That is the same defect `rejected.code` had for nine versions, with **less** protection —
there was no enumeration to diverge from, so nothing could be compared and nothing could go
red. Each of the three unnamed codes arrived in a feature PR that changed no contract:
`corpus-excluded` with `--across`, `ontology-moved` with `--at`, `trivial-predicate` with the
operator rules.

`ontology-moved` stays **out** of the frozen set, for the reason `anchor-at-revision` does: it
reports that the vocabulary moved between the revision asked about and HEAD, and no MCP call
names a revision.

The levels are frozen for the same reason the codes are. RFC-0018 says an error is not a
diagnostic — it is the rejection — and a server writing `error` here tells a client a query
was refused, on the field that exists to say it ran.

### What the 0.15.0 gate did not catch

`unordered-property` shipped in the CLI one commit before the comparison that exists to
freeze it, written as a string literal at its call site — invisible to the roster of names,
so both lists agreed about a code neither had heard of and the gate passed.

Naming the codes in one place only helps if nothing can name one somewhere else, which is a
property of the type rather than of the discipline. The rejection code is now its own type
with a private constructor: a literal at a call site does not compile, and the roster is the
only place a code can be minted. The omission still possible is a code left out of the frozen
list — and that is the one this gate reads.

## A tier that writes (contract 0.22.0)

`act` — one tier, and two tools when it was added: `propose` and `cycle`. A third, `doubt`, joined
at 0.50.0 and has its own section below. RFC-0005 froze thirteen names and every one
of them reads, so this is a change to a frozen contract rather than an addition, and
[RFC-0029](https://github.com/goedelsoup/yidam/blob/main/docs/rfcs/0029-write-tier.md) is the
argument.

**It is the one capability here that is permission rather than ability.** Every other key is
filled from what a server *can* back — a projected mirror holds no `.ont.yml`, so `ontology` is
false because it cannot be true. `act` is false on a server that could write perfectly well,
until a deployment says otherwise. **A server MUST NOT infer it**, and a server that could write
and was not told to declares `false`. A capability a process may discover about itself is an
ability; this is a policy, and a policy nobody stated is not one.

Three more clauses, and where one fails **a server that was told to write MUST refuse to start**
rather than serving the read tools with `act: false`. A silent downgrade leaves an operator who
wrote the declaration reading a running server as the answer to the question they asked.

| Clause | What it checks | Where |
|---|---|---|
| a git committer identity resolves | the committer the commit would take, in the corpus being served: the tool is the author | every transport, stdio included |
| the declaration is configuration | a corpus's own committed file, not an argv | — |
| every listening socket is loopback | `127.0.0.1` or `::1` | wherever the server binds one; vacuous over stdio |
| the peer is the person those describe | **nothing detects this** | the operator's declaration |

The fourth is stated because the third reads like a security boundary and is not one. Every
socket transport has an unbounded peer set — anything on the host reaches loopback, and a tunnel
in front of a loopback port is the remote case wearing clause three's clothes. What clause three
separates is *this machine* from *another machine* without inventing an authenticator, which is
the most a server can see from inside. That is exactly why `act` is configuration.

**What the tier means is *addressed to an agent that can act here*, not *performs a write*.**
`cycle` is in it and writes nothing. A server that declares `act` serves the actions and the
report that orients them; one that does not serves neither, so an agent never reads *here is your
next act* from a surface where it cannot act. A cycle report at a read tier would be a fourteenth
tool naming an act its caller cannot perform, which is the complaint the tier exists to answer.

**The only write is a proposal branch.** A run authors operational commits directly; every
*epistemic* commit goes to a `propose/*` ref, and nothing merges itself (RFC-0026). That is what
makes a write tier arguable where RFC-0020 declined one: the property the decline protected — a
person reading the branch — is enforced on the commits rather than by keeping the transport a
shell. The check is mechanical and a harness can run it: classify every commit the call produced
by leading verb and assert the epistemic ones are all on `propose/*`.

**The snapshot moves with a write, and today nothing observable moves with it.** Contract 0.9.1's
*freshness is a restart* becomes *startup, or the server's own last write*. A conforming server
MUST reload after a write and MUST NOT claim the reload changes an answer: `propose` builds its
commits against a temporary index and creates the ref with `update-ref`, so the working tree is
untouched, HEAD does not move, and every read tool answers byte-identically across the call. The
rule is in the contract because it costs one corpus re-walk on a call that already wrote to git,
and because the first act tool that *does* touch the tree is then not also a contract change.
RFC-0029 §2.6 records that the decision was made on a premise that turned out not to hold, and
why it stands anyway.

`corpus-acting/` is the fixture on which any of this is reachable — the only one declaring
`[serve] act = true`, and therefore the only one where a tier's refusal is checkable against a
server that really does decline it rather than against a hypothetical.

## Querying a dependency, on request (contract 0.11.0)

`query` gains an `across` boolean input, defaulting **false**.

`yidam query --across` shipped at #268 and this surface went three contract bumps without it,
so the composition story was split by consumer: an agent could `retrieve` from a dependency and
`get_node` one out of it, and could not ask the composed corpus a typed question that a person
at the CLI could ask.

**The default is the boundary.** A caller that did not ask must not be shown a foreign node.
Spanning runs **one execution per corpus**, never one over a merged node list — every result
carries `origin` (null for this repository, the package name for a dependency) and foreign ids
are qualified `pkg::class/name.yml`. A hop must not cross the boundary, and the way to
guarantee that is for no execution to hold two corpora's nodes at once. Two corpora sharing a
class name is not agreement.

**`scope` reports what happened, not what was asked.** A server with no dependencies installed
that is asked to span answers `local`, with the same rows a local run gives. That is not an
error and must not be reported as one — it is what the CLI already does, and `scope` is where a
caller learns whether its request took effect.

**An anchored spanning query enters each corpus through its own rows** (contract 0.59.0). Until
0.59.0 it was rejected `anchor-across`: the anchor was resolved once, against this repository's
nodes, while a spanning query runs once per corpus. It is now resolved once per corpus, each
against that corpus's own nodes of the classes its own ontology narrowed the step to, and each
walk starts from its own entries. `k` counts per corpus and `anchor.k_per` says so, on every
anchor. Each entry carries `origin`, and a dependency's is qualified `pkg::class/name.yml`.

A degraded spanning anchor is answered: every corpus falls back to keyword scoring over its own
candidates, under one `degraded` flag. `anchor-across` remains for an index with no row for a
dependency the step could enter. That is a remote index, which `index push` fills with this
corpus's rows alone, or a local one built without that dependency's rows. The message names
which.

**When the dependency set is read is part of the snapshot.** A conforming server answers a
spanning call from the corpus it loaded at startup, like every other tool. Reading dependencies
lazily on the first spanning call would create a *second* snapshot moment — a `tonpa install`
mid-session invisible to `retrieve` and visible to `query` — and the one-snapshot promise made
at 0.9.1 would then hold for some tools and not others. Freshness is a restart, for this too.

**Spanning is `query`-only, and that is a decision.** `pack` and `estimate` take no `across` and
a conforming server must not add one. A pack is context an agent writes *from*, and one mixing
two corpora would put a dependency's prose in a context window under this repository's class
names — where `omitted_by_class` would report `concept: 12` over two corpora that each mean
something different by `concept`. The receipt would be arithmetic over a category nobody
declared, which is worse than a pack that says it is local. `estimate` quotes a pack and
inherits the answer.

So the composition story, whole: `retrieve` and `get_node` reach a dependency, `query` may be
asked to, and `pack` and `estimate` are local by construction.

**The fixture has an installed dependency** (`upstream`, two nodes, its own class file
declaring `informs` and no local class declaring it). Before that, no case here could tell a
server that backs `across` from one that accepts the flag and ignores it — and none could
exercise a non-empty `absence.elsewhere` either, since there was no package to name.

It also carries two asks to `upstream` under `.yidam/asks/upstream/`, one open and one
answered (contract 0.33.0). `open_questions` lists the open one under `asks` and never among
`open_questions`, so a server that folds the two together, or lists the answered one, fails on a
count.

## Checking a citation before writing it (contract 0.12.0)

`check_citation` — one tool, at the new `dependencies` tier.

RFC-0019 made `cites:` a field of a node and #266 made a citation into a dependency
**verifiable**, by four checks that all run at `lint` time — which is to say after the citation
has been written into a file and committed to. An agent about to write one had no way to ask
whether it would hold.

**The surfaces that make a foreign node reachable are the ones that make a bad citation easy to
write.** `retrieve` answers from a dependency, `get_node` reads a node out of one, and 0.11.0
gave `query` the dependency set. An agent cites what it has just read, *confidently*, and none
of those tools says whether the citation will stand: the package may be installed at a
different pin than the one about to be written, and a `span:` is a claim about text that no
read-tool checks.

| Check | Severity | Answers |
|---|---|---|
| `external-citation-unresolved` | error | the package is not installed, or holds no such node |
| `external-citation-span-drift` | error | the cited span is not in the node, or there is no span |
| `external-citation-pin-moved` | warn | the pin cited is not the pin installed |
| `external-citation-unpinned` | info | a path dependency carries no pin to cite |

**A server MUST answer from the same predicate its gate uses.** The four checks and this tool
are one rule read two ways; re-deriving them beside each other is how the two come to disagree
about what a citation is, and the disagreement would be invisible until a corpus passed the tool
and failed the gate. This is `query`'s argument for being a call into the CLI's own traversal
rather than a second walk.

**`holds` and `gates` are different questions.** `holds` is false when anything fired; `gates` is
true only at error severity. A stale pin is a normal state — it is pinned deliberately, and
escalating it would let a producer cutting a release turn a stranger's CI red without the
stranger changing anything, the exact failure a pin exists to prevent. So a caller reading only
`gates` writes a citation it was warned about, and one reading only `holds` treats a warning as
a refusal.

**`package` is required and `node` is not.** Without a package there is no question — nothing
names a corpus to check against. Without a node there is still a question, and its answer is
`external-citation-unresolved`, the same finding the gate gives, so it comes back as one rather
than as a schema error. A server that made `node` required would have put a frozen check id out
of reach of the surface that exists to report it.

**The installed set travels with the verdict** — `package`, `pin`, `kind` — so a caller that got
a name wrong corrects without a second call, which is `check_subject`'s `vocabulary` and the
whole point of asking before the act. `pin` is reachable no other way here: it is the value a
correct `commit:` must carry, and an agent left to guess it writes `external-citation-pin-moved`
into the corpus on its first try.

**Span verification reads the startup snapshot**, settled the way 0.9.1 settled `query --select
body`: the same corpus `get_node` and `query --across` answer from. A verdict read through to
the working tree would call a citation sound against text no other tool on that server can show
you. Freshness is a restart.

**No fixture corpus needs a `cites:` in it, and none has one.** The citation is an *input* to
this tool, not something read out of a node — which is the whole point, since the citation
being checked has not been written yet. A `cites:` added to `corpus/` would be a fixture no
case asserts on, and would change the node text every `retrieve` case scores against.

### Why it is a tier and not `core`

A server that resolved no dependency can serve this tool and answer
`external-citation-unresolved` to every citation put to it — correct every single time, and a
statement about a dependency set it does not have. That is the shape 0.11.1 forbids one tier
over, where a server with no `.ont.yml` must not report `class-unpopulated`.

So `dependencies` is true **iff the server resolved at least one installed dependency**, exactly
as `ontology` is true iff the corpus has class files. It is a fact about the corpus and not
about the build: reading what a repository depends on needs none of the network the `tonpa`
feature buys. A projected mirror carries no `.yidam/tonpa/` and declares false.

`corpus/` has `upstream` installed, so it declares true. `corpus-unschematised/` installs
nothing, so it is the corpus on which **both** optional tiers go unbacked — and the one where
this tool's refusal is checkable against a server that really does decline it.

## Which kind of nothing (contract 0.10.0)

`retrieve` gains `rejected` and `absence`. Both are always present and at most one is non-null.

0.8.0 answered *why is this empty* for `query`, `pack` and `estimate` — the surfaces where the
ontology derives the reason. It did not touch `retrieve`, which is the tool an agent reaches
for **before** it knows enough to write a query. There, `results: []` still meant all of: the
corpus has nothing on this subject, the query's words are not the corpus's words, the class
filter names a class holding no instances, and the class filter names a class that does not
exist.

**The last one was not an absence at all.** `retrieve` took a `class` argument and never read
it, so `retrieve("hydropeaking", class: "gauge")` against a corpus declaring `gage` returned
zero results and reported nothing wrong — the exact failure `query`'s `unknown-class` rejection
exists to prevent, one tool over, on the more-used tool. It is now rejected *before* the
search: a filter that cannot match cannot produce a true negative, and searching with it would
report a typo as a fact about the corpus.

| Code | Path | Means |
|---|---|---|
| `class-unpopulated` | either | the ontology declares the class and no node here or in a dependency belongs to it |
| `class-undeclared` | either | no node carries the class **and** this corpus declares no ontology, so a misspelling and an empty class cannot be told apart |
| `class-unindexed` | vector | the index holds no rows for the class though the corpus holds instances — it was built before they were written |
| `index-empty` | vector | the index holds no rows and there was nothing to search |
| `query-no-terms` | keyword | the query contains no searchable terms |
| `no-term-match` | keyword | none of the nodes searched contains any word of the query |

**Four of the six have cases, and the two that do not need a vector index.**
`class-unpopulated`, `class-undeclared`, `query-no-terms` and `no-term-match` are each forced
by a case that fails a server not implementing it — `class-undeclared` only since
`corpus-unschematised/` shipped, and `query-no-terms` only since somebody counted. The
remaining two, `class-unindexed` and `index-empty`, are reachable only on the vector path, and
no fixture here has an index: that is the same condition `keyword-degraded.json` pins, so a
corpus that made them reachable would break every case beside them. They are frozen and
unforced, like `stale_contract` one section down, and for the same reason — a server that
reaches the state will otherwise invent a string.

**A smaller shape than `query`'s, deliberately.** `{code, message, instances}` — no `step`,
because `retrieve` has no steps, and no `elsewhere`, because `retrieve` already searches every
installed dependency. That field exists on `query` to point at corpora a local walk did not
read; here it would be empty on every response by construction, which is a field that teaches
a client nothing and costs it a branch.

**`instances` is the denominator the message is about**: how many nodes the class filter
admitted to the search. *None of four* and *none of nine hundred* are different facts about a
corpus, and it is the whole difference between `no-term-match` and `class-unpopulated`.

**The `core` tier is why `class-undeclared` exists.** Unlike `query`'s family this tool cannot
hide behind the `ontology` tier: a server with no `.ont.yml` backs `retrieve` and can derive
*neither* class row — it cannot reject an unknown class, because none is declared, and it
cannot call one unpopulated, because nothing declares it a class at all. A server MUST NOT
report `class-unpopulated` on an unschematised corpus; that asserts an ontology it does not
have. It says which case it is in instead.

**The semantic path says more than a threshold would.** There is no score threshold and a
conforming server must not invent one — that would be a claim about a model rather than about a
corpus. But nothing is dropped for scoring badly, so an empty vector answer is not a *weak*
answer: it is proof the filter admitted no rows at all. That is derivable without asserting
anything about similarity, and it is what makes `class-unindexed` reachable — the one diagnosis
the keyword path is blind to. A weak-but-non-empty answer stays undiagnosed.

## Which corpus, and when (contract 0.9.1)

Two keys on `query`'s response, both always present, both about the same question: *what is
this answer about?*

`kind` is `query`. The CLI's `--between` emits a **series** — a row per commit in a range —
under the same RFC-0016 envelope at the same `format_version`, so without a discriminator a
client tells the two shapes apart by testing for a key that is absent. That is precisely the
inference `at` exists to forbid one field over.

`at` is the commit the answer is about, and null for the working tree. A server answering from
its loaded corpus reports null; the CLI's `--at` reports `{rev, commit, date}`. It is on
**every** response including a rejected one: a refusal about a tag and a refusal about now are
different claims, and a client must never infer which it holds from a missing key.

### The corpus is the one loaded at startup — `select=body` included

Every read a `serve --mcp` process makes comes from the corpus and index built on disk when it
started: `retrieve`, `get_node`, `neighbors` and `query` alike. `select=body` returns the node
text as it was read then, not as the file reads now, so a long-running server answers with the
corpus it was started against until it is restarted.

This is deliberate rather than incidental. A `body` that reached for the working tree at
request time would be one field, on one tool, answering about a different corpus than every
other field beside it — including `at`, which would still say null, meaning *the corpus this
server holds*. The staleness banner at connect time reports the same snapshot. A server that
wants freshness restarts; it must not make this one field live.

## Quote before, account after (contract 0.9.0)

One tool, `estimate`, at the `ontology` tier. An agent budgets in tokens and, until this,
could only discover what a retrieval cost by paying for it — so the only strategy available was
to ask for less than might be needed and hope.

**It is cheap for the caller and not for the server, and that asymmetry is the whole point.**
Knowing exactly what a query costs means running it, so a quote is the answer with the prose
withheld. The server holds every node either way — the same reason `nodes_read` refuses to
count the corpus load — and the caller pays for what comes back. A conforming server returns no
rows here, and runs the traversal exactly **once**: a quote that resolved a similarity anchor
twice charges double for the thing it exists to call affordable.

```text
8 node(s) match — priced against a budget of 200 token(s)

  select                          chars    ~tokens
  node,class,label                  639        159  fits
  node,class,label,description     5991       1497  over budget
  node,class,label,body            8512       2128  over budget
  a context pack                   6138       1534  over budget

  chars are exact; ~tokens is chars/4 — use chars with a real tokenizer
```

**A table, because the decision is not whether.** A caller has its question either way; what it
chooses is how much of each node to ask for. Every row prices the same match set at a different
`select`, cheapest first, and `fits` is the verdict against the quoted budget — null exactly
when no budget was given.

**`chars` is exact and `tokens` is not.** `chars` is the serialized length of the payload that
would come back; a server that rounds it has broken the only promise here. There is
deliberately **no range**: a range would be a second invented number laid over the first, and a
caller with a real tokenizer needs the exact figure rather than a wider guess.

**`limit` is part of the call, so it is part of the quote.** Projections are priced at it;
`pack` has no limit, so its row prices the whole match set. The two sit side by side because a
caller comparing them is comparing a page of names against the corpus's prose.

**A quote of zero reads as cheap**, which is why `absence` is carried here too. A caller told a
query costs nothing, and not told the class is unpopulated, has been handed the most affordable
possible way to learn nothing. `pack.chars` on an empty answer is not zero — the pack carries
the diagnosis, and that is the part worth paying for when there is no answer.

**Speculative, and said so.** This is the one tool added on a guess about how callers behave
rather than on a measured gap. Nothing else depends on it, it reads nothing new, and it
computes entirely from what `query` already produces.

## Where a corpus is ignorant (contract 0.8.0)

`query` and `pack` gain `absence`: **why** an answer is empty, when it is.

Zero rows is otherwise indistinguishable from a bad embedding, a class nobody has written
into, and a corpus that genuinely has no view. A caller that cannot tell those apart fills the
gap from its own weights — confidently, and under a claim that will be attributed to having
worked in the corpus. `retrieve` already has the right instinct one door over: it degrades and
says so rather than quietly answering worse. This is the same principle applied to **coverage**
rather than to method.

Every code is read off something the corpus *states* — a class the ontology declares, a
relationship a class licenses, the edge set the gate resolves — so the diagnosis can be trusted
at the moment it matters most.

| Code | Step | Means |
|---|---|---|
| `class-unpopulated` | entry | the ontology declares the class and it holds no instances |
| `predicate-unsatisfied` | entry | it holds instances and none satisfies the predicate |
| `anchor-empty` | entry | the similarity anchor resolved to no entry node |
| `relationship-unauthored` | hop | a class in the source set declares it and no instance authors it |
| `relationship-unknown` | hop | no class declares it and no instance authors it |
| `no-edge-from-here` | hop | authored elsewhere, and by nothing that reached the previous step |
| `edge-lands-elsewhere` | hop | edges were followed and nothing they landed on satisfied the step |
| `no-match` | either | none of the above; reported rather than asserted away |

**`relationship-unauthored` is worth the most, and is why the corpus declares `supersedes`.**
A relationship a class licenses and no instance uses is either an ontology that reached past
its corpus or a gap worth an open question — and it is invisible from every other angle: the
class file says it exists, the gate has nothing to complain about, and the traversal comes back
exactly as a mistyped name would. It is split from `relationship-unknown` because the two
return identically and their repairs are opposite; one code for both answers a misspelling with
a sentence about the ontology.

**Absence is not a rejection.** `rejected` says the query is wrong; `absence` says the query is
right and the corpus is quiet. A server reporting a typo as `class-unpopulated` tells a caller
its mistake was a true negative. Both keys are on every response and at most one is non-null.

**`elsewhere` is a pointer, not an answer.** It names installed packages holding what this
corpus does not, and whatever it names is *that* corpus's claim. Empty by construction on a run
that already spanned the dependency set — it looked — and on a run about a past commit, because
a dependency set has no history and naming today's packages to explain an older corpus's
silence would be an anachronism dressed as a lead.

**On `pack` it matters more.** A pack is what a caller reads *as* the corpus, so an empty one
that says nothing is a context window asserting the corpus has no view. A conforming server
renders the diagnosis into `text` as well as into the field: the artefact travels without the
envelope around it.

## Packing for a goal (contract 0.7.0)

One tool, `pack`, at the `ontology` tier — `query`'s answer rendered as prose, filled to a
token budget, with **an account of what did not fit**.

The static whole-corpus export already stated the principle and delivered it: *an honest
account of what it contains, so a caller can report what it wrote rather than what it was
given.* It is whole-corpus and static. The moment an agent has an actual question there was no
equivalent, and it fell back to top-k with nothing said about the rest.

| | Says | A caller can |
|---|---|---|
| `retrieve` | here are 5 nodes | nothing about the rest |
| `query` | 12 of 40 matched | know how much it is missing |
| `pack` | 12 of 40, and the 28 dropped were `recording` | spend more budget, or report the gap |

**The receipt is the contract; the prose is not.** No case pins a byte of `text` — a server
whose sections carry different headings conforms, and a case pinning `written: 2` on a corpus
of four would freeze one implementation's layout on every other. What is frozen is the
accounting: `written + omitted == reachable`, `omitted_by_class` sums to `omitted`, and
`reachable` is the count **before** the budget. A server reporting the post-budget count
answers `12 of 12`, which is what silent truncation looks like from the inside.

**The receipt is also the floor.** A budget too small to hold the account itself cannot be met,
and `budget.over_budget` says so rather than the pack dropping its own receipt to fit — which
would produce a pack that silently holds nothing, the failure mode arriving through the door
marked compliance. Whenever one node is written, the pack fits.

`budget.basis` names how the estimate was computed (`chars/4` for a server that does not
tokenize). An honest approximation, stated, beats a precise-looking number computed with the
wrong tokenizer.

## Walking by the types (contract 0.6.0)

One tool, `query`, at the `ontology` tier. It is the answer to a gap that had been open since
the ontology acquired relationship names: **the graph was typed and the only way to walk it
was an undirected flood.** `neighbors` chains outbound and inbound edges unconditionally,
filters on neither relationship nor direction, and carries both out as *labels* on the result
while reading neither as an input. A server offering only that has typed its graph and left
no way to walk by the types.

`query` takes a path — `concept -enables-> concept`, `concept <-enables- concept`,
`*[claim_tag=open]`, `concept~"embedding space" -relates-to-> concept` — and answers with the
nodes, the diagnostics, and what the walk cost.

**Its tier is `ontology`, not `graph`, and the reason is worth stating.** The tier names what
the *diagnosis* needs. Without `.ont.yml` every class name and every relationship is accepted,
so a misspelling comes back as zero results — indistinguishable from a true negative, which is
the one failure this tool exists to prevent. A server that backs `ontology` and holds no edges
is fine: its hops are licensed and match nothing, which is a true statement about its corpus.

Three distinctions a conforming server has to get right, each with a case:

| | Means | `rejected` |
|---|---|---|
| **rejection** | the query is wrong — unknown class, unlicensed edge, unprojectable field | `{step, code, message}` |
| **diagnostic** | the query ran and something is worth saying — an undeclared relationship under a non-exhaustive `edge_policy`, a `*` narrowed to the classes declaring a property | `null` |
| **empty** | the query was well-formed and matched nothing | `null` |

A server that promotes diagnostics to rejections refuses legal queries: a non-empty `edges:`
says *these relationships exist*, not *and no others may*, and reading it as the second put 210
errors on a compliant corpus. A server that demotes rejections to empty results tells an agent
its typo was a true negative. Neither is signalled with MCP's `isError` — a rejection is an
answer, and a client branches on `rejected.code`.

**The anchor.** `class~"…"` enters by similarity and leaves by typed edge. It is
class-qualified because a hop's verdict depends on the source class's `edge_policy`, so a bare
anchor could not be typechecked before it ran. It is an *entry* — only the first step may carry
one, and a later one is refused rather than reinterpreted as a similarity filter. It is
**local**: unlike `retrieve`, it must not enter through an installed dependency's node, because
the response says `"scope": "local"`. And it degrades on the keys `retrieve` already
established, with the same present-and-null discipline and the same frozen reason strings —
carried on `anchor`, and deliberately *not* duplicated at the top level, because a query with
no anchor performed no retrieval and a `degraded: false` there would read as retrieval having
succeeded.

## Assertions, not documents (contract 0.5.0)

Four tools were added at 0.5.0. Three are `core`; `licensed_edges` introduces the `ontology`
capability, because a projected mirror can hold nodes and edges and hold no `.ont.yml`.

| Tool | Tier | Answers |
|---|---|---|
| `claims` | core | the assertions a corpus makes, with the standing each is made at |
| `check_subject` | core | is this commit subject in vocabulary, before the commit is written |
| `claim_tags` | core | the three tags, their meanings, and how each may be written |
| `check_citation` | dependencies | would this `cites:` into a dependency hold, before it is written (added at 0.12.0, above) |
| `licensed_edges` | ontology | what a class declares it may link to |
| `query` | ontology | a typed path over the graph (added at 0.6.0, above) |
| `pack` | ontology | that path's answer, budgeted, with what did not fit (added at 0.7.0, above) |
| `estimate` | ontology | what either would cost, before paying for it (added at 0.9.0, above) |

The first exists because the other five tools all return **nodes**, and the unit of assertion
here is not the node — it is the claim. A node is 2–10 sentences by the model's own rule, so
an agent asking what is known about something pays node-sized tokens for a claim-sized answer
and learns the standing only if the tag survived into the prose.

The last three exist because the practice was prose an agent reloaded every session. A norm
holds when something echoes it back inside the act; for a human writing a commit that echo is
`lint --commits`, and for an agent it should be a call made *before* the act. Compliance by
asking, rather than by having remembered.

**`claims` names the ground twice.** `sources` holds catalog entries and `decisions` holds the
ids of the decision records the claim's node rests on, by the rule `verified-unsourced` uses.
Both are always present. A claim resting on a record alone has `sources: []` and a non-empty
`decisions` (corpus `corpus-decided`).

**`claims` serves the tag or serves nothing.** There is no untagged arm, and the rule for what
counts is the one the reports use — not a line-oriented markdown claim parser, which reads
`class: gage` as a claim over a YAML instance. The SDK carried one until #714 retired the
markdown node model it belonged to.
The full predicate is in `tools.json`'s notes for the tool; the part most easily got wrong is
that the invariant is *never make the corpus look better-evidenced than it is*, which is not
the same as "when in doubt, drop it": dropping an `[open]` promotes too.

## The degraded signal

`retrieve` MUST always carry `degraded`. `false` only when the query was embedded with the
index's own contract (`embed.config.json`); `true` for keyword fallback, for an absent index,
and — this is the arm that gets missed — for an index built with different embedding
settings. A server that lazily builds its own index on first use and reports `degraded: false`
is answering from a different vector space and saying it is not.

Omitting the flag is not an option the contract offers. There is no third state.

### And why (contract 0.4.0)

`degraded_reason` is required alongside it, and is null exactly when `degraded` is false —
null rather than absent, the convention `origin` already follows, so a client testing the key
never has to distinguish "not degraded" from "a server too old to say why".

| Value | Means | Repair |
|---|---|---|
| `no_index` | The corpus has no vector index | Build one |
| `no_vector_support` | An index exists; this build cannot read it | Install a build carrying the vector dependencies |
| `stale_contract` | An index exists, built with different embedding settings than this server would use | Rebuild the index, or embed with its contract |

The bare boolean made two different repositories look identical: one that never built an
index, and one whose index the running binary cannot read. Both answer from keyword search,
only one is fixed by indexing, and a client — or a person reading a startup banner — told
just `degraded: true` cannot tell which it has. yidam's own CLI acquired exactly that pair
the moment `serve` moved into the light default set, which is what forced the field.

**Precedence is by what must be fixed first, not by what the server notices first.** A build
with no vector support looking at a corpus with no index reports `no_index`: indexing is the
repair either way, and the missing artefact is the nearer cause. `no_vector_support` is
reserved for when the artefact is present and only the binary is in the way. That rule is
what lets `cases/retrieve/keyword-degraded.json` pin a single value every build of every
server must answer with — a case whose expected value changed with the harness's build would
be no freeze at all.

`stale_contract` is named here and emitted by no server in this repository: the Rust CLI
never re-embeds, so it cannot reach that state. It is frozen anyway, because a server that
does reach it will otherwise invent a string, which is the drift this directory exists to
stop.

## The corpora

`corpus/` is the tree a case runs against unless it names another — a four-node `concept`
graph, small enough to read in one sitting and shaped so each case has exactly one thing it
can fail on. Stage it as a repository: copy it to a scratch directory, `git init`, commit
once. The Rust harness (`yidam/cli/tests/suite/mcp_serve.rs`) does that in ten lines, and so should
every other.

It ships here because the counts in `cases/` describe it and nothing else. For a while it did
not: the corpus was written as heredocs inside that Rust test, so a case asserting
`count: {open_questions: 3}` named nodes a consumer had no way to see. One did the reasonable
thing and re-expressed every `count` and `equals` against a corpus of its own — which turns a
conformance suite into a check that a server agrees with itself. Asserting a case's `count`
directly is the obvious way to consume these files, and it is now also the correct one.

| Node | Why it is there |
|---|---|
| `concept/knowledge-graph` | The only node that is **not** open, and the only one with an outgoing edge. `retrieve` ranks it first for `knowledge graph`. |
| `concept/traversal` | Open by its **label**. Nothing points out of it, so `neighbors` can answer from it only by walking the edge backwards. |
| `concept/retrieval` | Open by an **[open] claim in its body**. |
| `concept/embedding-space` | Open by a **declared `type: claim` property**, and no other way — no `?`, no bracketed token anywhere in the file. |

`concept.ont.yml` also declares `supersedes`, a relationship **no instance authors**. It is
the only way to reach `relationship-unauthored`: a relationship a class licenses and nothing
uses returns zero rows exactly as a mistyped name does, and without a declaration nobody has
used, no case here could tell that arm from `relationship-unknown`.

`concept.ont.yml` declares the alias `idea`, and `knowledge-graph` the abbreviation `KG`.
They are the only aliases here. A `class` argument of `idea` filters to `concept`, and a
`retrieve` for exactly `kg` carries the entry that named its hit (RFC-0076).

`concept.ont.yml` declares `claim_tag` as `type: claim`. Without that declaration the third
arm of the open-question predicate reads nothing — which is exactly why the node is here: it
is the arm a server can omit and never notice, because on a corpus that declares no such
field a two-arm server returns the identical set.

### A corpus with no ontology (contract 0.11.1)

`corpus-unschematised/` holds two `gage` instances and no `.ont.yml`. It exists because
`class-undeclared` was a frozen `retrieve` code that **no case over `corpus/` could force a
server to implement.**

That code is derivable only where nothing declares a class at all: a server with no `.ont.yml`
backs `retrieve` — it is `core` — and can derive *neither* class answer. It cannot reject an
unknown class, because none is declared, and it cannot call one unpopulated, because nothing
declares it a class. `corpus/` declares `concept` and `note`, so its class set is never empty
and that branch is unreachable from every case beside it. A conforming server could report
`class-unpopulated` for an unschematised corpus — the precise thing this document forbids,
because it asserts an ontology the server does not have — and pass the whole suite.

The `capability` key could not close it. That gates cases by *server*, and the problem is the
*corpus*: this repository's server declares `ontology: true` against `corpus/` because that
fixture has class files, and one fixture meant every case ran against it.

| Case | What only this corpus can express |
|---|---|
| `retrieve/an-unschematised-corpus-cannot-tell` | a class filter matching nothing is `class-undeclared`, and **not** `class-unpopulated` |
| `retrieve/nothing-declares-a-class-so-nothing-calls-it-wrong` | a filter naming a class that *has* instances returns them with `rejected: null` — nothing declares a class, so nothing can call the name wrong |

The second is what keeps the first honest: without it, a server that rejects every `class`
filter on an unschematised corpus and reports `class-undeclared` on the way past passes.

It is also the only corpus on which a tier goes unbacked — since 0.12.0, both of them, since it
installs no dependency either — which is what made the refusal rule above testable, and it is
where the `ontology` tier's own sentence — *its cases are skipped rather than passed* — is
finally checkable against a server that really does declare false.

**One consequence reads as a gap and is not.** `query`'s `unschematised` is always `false` on
this surface, and no case asserts the `true` arm because none can: the only corpus that would
produce it is one where `query` is not served. The field is reachable from a CLI, which has no
capability gate, and unreachable from a conforming server.

### A corpus that enables a source pack (contract 0.28.0)

`corpus-sourced/` is the only corpus that enables a pack, so it is the only one on which the
`sources` tier is reachable. It declares `[serve] offline_sources = true`, so every case reads
recorded fixtures and none depends on what Crossref answers today. Its search fixture lists four
results, and one has no DOI. A server answering four has offered an identifier `source add`
cannot take. The catalog already holds `doi:10.1000/xyz`, so `catalogued` has a path to report.

### A corpus whose dependencies are published (contract 0.64.0)

`corpus-cited/` installs three dependencies, and the lock records a `public_base` for one of them,
none for the second, and an address nobody can follow for the third. It is the only corpus on which
the `openai` profile cites a dependency's node, and so the only one where a server that cites it
under its own base, or by its qualified id, answers something wrong.

### `corpora.json`

Which corpora ship, why each exists, and the part of the handshake each one **decides**. Not
the whole block: `retrieve.vector` depends on the build and `phases`/`sangha` on whether the
server reads a working git repository, and freezing those here would pin a fact about a binary
onto a directory of YAML. What a corpus decides, it decides for every conforming server — so a
harness asserts it right after `initialize`, which is where a server pointed at
`corpus-unschematised/` and still claiming `ontology: true` is caught.

A corpus that ships, one that is registered, and one a case names are one set, and the Rust
harness discovers all three rather than listing any. A directory no case names is a fixture
nothing runs; a registry entry with no directory stages nothing.

## Cases

`cases/<tool>/<name>.json` is a call and the shape its response must have. `corpus` names the
tree it runs against and defaults to `corpus`, so a second one was added without touching a
single existing case. Cases assert invariant fields — `degraded`, the node model, `direction`
— and never embedding scores, which are a property of a model rather than of a contract.

A server declaring a capability MUST pass its cases. One declaring it absent MUST return a
capability-not-supported error, and its cases are skipped rather than passed.

**Every name in an `expect` block is a dotted path.** `count`, `each`, `nonEmpty`,
`everyItemHas` and `fields` resolve `cost.nodes_read`, `anchor.entries` and `steps.0.classes`
the same way `equalsAt` always did; a single segment means what it has always meant. This
arrived with `query`, whose response is the first with structure below the top level — a
harness that could only assert on top-level keys would have had its cases written against a
flattened response, which is a second shape for one answer. `fields` asserts a key is
present, so a dotted name holding null passes it, and a missing parent is a failure (#2048).

**`absentAt` lists dotted paths whose last key must not be present** (#2025). The other
assertions cannot say it: a harness that reads a missing key as null, as most JSON libraries
do, cannot tell `"cardinality": null` from no `cardinality` at all, so a case could claim a key
was absent and check nothing. A key holding null is present, and so is one holding `""`. The
parent must exist: `edges.9.cardinality` against two edges is a failure, not an absence.

**`presentAt` is the counterpart: dotted paths whose last key must be present, null allowed**
(#2044). It is how a case holds a key the contract makes null rather than absent below the top
level, as `origin` is on a `query` result. `equalsAt` cannot, for the same reason: its null
passes on a missing key. The parent must exist here too. Over every item of an array, `each`
already asserts presence.

**An `expect` block holds these keys and no others:** `fields`, `equals`, `equalsAt`,
`nonEmpty`, `count`, `each`, `everyItemHas`, `absentAt`, `presentAt` and `refused`. A harness MUST fail a
case carrying any other, rather than skip it. A case whose assertion the harness does not read
passes there while saying more than anything checks.

**A case whose `expect` is `refused` is a call the server must refuse** (contract 0.41.0). The
answer is a tool error (`isError: true`) whose text contains the string `refused` gives, and it
carries no `structuredContent`, so there is no `outputSchema` to check it against.

## A question's words (contract 0.44.0)

| Tool | Tier | Answers |
|---|---|---|
| `covers` | core | which content words of a plain-language question the corpus has a name for, before the question is asked |

It reads names only, never a description, and makes no retrieval call. It is advisory: a pass says
the words are present and not that the question is answerable (RFC-0077, #1906). The call record
gains an `unmatched` key on every line, the count of a `covers` question's unmatched words and
null for every other tool.

### Across the dependency set (contract 0.68.0)

`covers` takes `across` (RFC-0100 §3.1, #2800). With it, the corpus being served and each installed
dependency keep a vocabulary each. Every matched row lists the corpora that name the word, and
`across.spans` is the fewest corpora that between them name every matched word.

- **The set read is the set `query`'s `across` reads.** A live path dependency is in it and is
  marked `unpinned`.
- **A server with no dependency installed answers for its own corpus.** `across.corpora` then has
  one entry.
- **A call without the argument carries neither `across` nor a row's `corpora`.** Its vocabulary
  gained a class's declared other names in 0.70.0, below.
- **It is not `query`'s spanning.** It returns no node of any corpus. `pack` and `estimate` still
  take no `across`.

A new optional argument and new keys on one tool's answer, so this is a minor.

### A dependency is asked in its own words (contract 0.69.0)

A spanning `query` asked each dependency for a class by the slug the caller wrote. One that files the
same class under another slug was left out, even where it declares the caller's word (#3097).

- **Each step's class is looked up in the dependency first.** By slug, then label, then a name the
  class declares with `aliases:`. It is the reading `absence.elsewhere` and `covers` with `across`
  make, so the three agree about which dependency names a class.
- **A match by label or other name is said.** The new diagnostic code `class-resolved` carries it.
  The row shows the class its own corpus files it under.
- **A name two classes share chooses neither.** That dependency is `corpus-excluded`, and the
  message names both.

`corpus-renamed/` is the corpus for it. Its `partner` dependency files `organization` as `company`,
and has two classes that answer to `zone`.

A new code in a frozen vocabulary, and rows where there were none, so this is a minor.

### A class's declared other names (contract 0.70.0)

The names a class declares with `aliases:` are class names to `covers`, with `across` and without it
(#3098). A call with `across` already read them. A call without it did not, so the two disagreed
about one corpus. `cases/covers/a-class-is-named-by-a-declared-other-name.json` asks without it.

A node's own `aliases:` are in neither vocabulary. Whether they should be is not decided.

A word that was unmatched can now be matched, so this is a minor.

## The agents a declaration's commit names (contract 0.71.0)

An edge's `review` from `licensed_edges` gains an optional `agents` (RFC-0078 §8, #2923). It lists the
`Co-Authored-By:` values of the writer commit whose address is a known agent harness's, as written.

- **`state` does not change.** `attested` beside `agents` is a signed commit an agent took part in,
  and not a review.
- **It is absent when no line matches**, never null and never empty. Absent means unknown.
- **The addresses are in the tool's notes.** A server that knows none of them omits the key.

No case here asserts it. The harness commits a corpus as an ordinary author with no trailer, so
yidam's own tests hold it. A new optional key on one tool's answer, so this is a minor.

## Which tags a node asserts (contract 0.72.0)

`open_questions` and `claims` read a node's file by its YAML, and not by its bytes (#3340).

- **A qualified `open` is open.** `[open — for the second period]` is an entry in `open_questions`,
  as `[open]` is. The edge arm already said so, and `claims` already served it.
- **A tag the node does not assert is not served.** That is one in a comment, one that is a link's
  label, the brackets of a YAML list, and everything under a top-level `cites`.
- **A file that is not YAML** may still be read by its bytes.

`corpus-tagged/` is the corpus for it, with one case for each tool.

A corpus can gain open questions and lose claims, so this is a minor.

## A reader's question (contract 0.50.0)

| Tool | Tier | Writes |
|---|---|---|
| `doubt` | `act` | one `open:` commit on `propose/doubt/<head>`, holding a reader's words about one node |

The tier's second write, and the only tool that carries a caller's text into a commit (RFC-0088,
#2304). What a conforming server holds to:

- **The commit asserts one thing:** a reader said these words about this node at this commit. The
  record is a finding record under the node's `yidam:` key. Its `check` is `reader-doubt`, and its
  `detail` is the argument as sent.
- **The words are carried as given, or not at all.** One line, at most 500 characters. A server
  MUST refuse words that hold an evidence tag, a markdown link or a bare URL, and MUST NOT
  rewrite them to pass. It finds them by counting claims, prose links and URLs in the node's
  whole text, the `yidam:` key included, before and after the record. A gate that skips the key
  counts none of them as the node's own, so the count is not the gate's (contract 0.50.1, #2371).
- **One commit per doubt, appended.** The branch is `propose/doubt/<head>`, and never the
  `propose/<head>` branch `propose` creates. The same words against the same node answer
  `already: true` and write nothing, on the branch or once merged.
- **No tool closes one.** `propose` MUST NOT draft a `close` for a `reader-doubt` record.
- **A refusal begins `doubt-refused`.** A tier the server does not serve is refused
  `capability-not-supported` first, as for every tool.

It reloads the snapshot after a write, as `propose` does, and no read tool answers differently
across the call. The six cases under `cases/doubt/` run against `corpus-acting/`, and the one that
drafts passes `dry_run`, because cases on one corpus share a staged repository.

## The HTTP transport (contract 0.65.0)

A server reached at a URL answers some requests before any tool sees them. The `transport`
section of `tools.json` declares those answers (RFC-0099 D13, #2603): each path with the methods
it accepts, the statuses it answers, and the codes it refuses with. They were in
`docs/mcp-server.md` and in no version, and a probe path is read by a manifest somebody else wrote.

- **It binds a server that speaks HTTP.** One that speaks only stdio owes none of it.
- **The code is matched and the words are read.** A refusal's body is `<code>: <words>`, the rule
  0.56.0 set for a tool error. `transport.refusals` gives each code its status.
- **An entry under `paths` covers the methods it lists.** `otherwise` covers every other method
  and path.
- **Response headers are not declared.**

The Rust server's `http.rs` can answer no path or refusal that `transport.rs` does not list. Its
unit tests compare that list with this section, then send every kind of request and compare what
comes back.

### A server told to stop (contract 0.67.0)

A server that is told to stop answers the calls in progress and takes no other (#2780). From
that moment `/readyz` and a new request to `/mcp` are refused `stopping`, a 503. `/healthz` still
answers 200, and a request already being answered is answered before its connection closes.

`stopping` is new on two paths that were already declared, so a request that worked may now be
refused. That is why this is a minor and not a patch. How long the calls in progress are given is
the server's to choose, and the refusal's words name it.

## Resources and prompts (contract 0.66.0)

The `resources` section of `tools.json` declares the five `resources/*` and `prompts/*` methods, the
`yidam://` URI templates, and the shape of a prompt (RFC-0099 D14, #2604). Changing a template moves
the version. Renaming a prompt never does.

**A client lists prompts and does not depend on a name.** A corpus serves its own skills, so the set
differs per corpus, and a corpus's own skill shadows a plugin skill of the same name.
