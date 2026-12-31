# RFC-0098 — A question is answered from evidence the toolchain computes, by a model that only routes and phrases

- **Status:** Draft
- **Commands:** `answer`
- **Surface:** `tool evidence`
- **Track:** I81
- **Relates to:**
  - RFC-0022 (which settled that the CLI calls no remote model and that a model's verdict
    gates nothing). Both decisions are kept, and §3 and §2.4 lean on them.
  - RFC-0007 (the index layer)
  - RFC-0033 (the remote index)
  - RFC-0060 (passages). This RFC reads the index they build and changes none of them.
  - RFC-0018 (the query surface). §4 has a model write a query, and the shipped parser decides
    whether it is one.
  - RFC-0017 (claims and their standing). §1 carries a claim's standing into the evidence, and
    §2.3 prints it.
  - RFC-0026 (runs)
  - RFC-0042 (calculators)
  - RFC-0079 (`intersect`). §1.3 reads what they committed and runs none of them.
  - RFC-0005 (the MCP tool contract). §1.5 adds one read tool to it.
  - RFC-0003 (the light binary). §1 and §2 must run in it.
  - RFC-0077 (`covers`). §1.2 uses it as the first step, and never as a reason to stop.
  - RFC-0090 (the `dates` clock) and #1200 (the `superseded` clock). §1.6 reads what both
    compute about a node.
  - #3269 (what clears a re-read). §1.6 waits for it.
- **Versioning layers touched:**
  - **The bump.** None while this is a Draft. It adds no command, tool, file or feature yet.
  - **CLI, when built.** Minor. One command, `answer`, with `--plan` and `--check` in the
    light build and generation behind a feature outside the default set.
  - **MCP contract, when built.** Minor. One read tool, `evidence`, and one key, `review`, on
    `get_node`.
  - **Bench.** A corpus may carry `.yidam/bench/questions.yml` beside `goals.yml`.
  - **Index format, bundle format, lock, prelude, class schema.** None.
  - **SDKs' parity functions.** None before phase 5. Open question 4 asks what phase 5 costs.
- **Parent epic:** #2636
- **Downstream reference case:** none yet. Phase 0 (#2638) builds it, and it must include a
  derived corpus. The Problem section says why the example corpora cannot carry it alone.

## Summary

A corpus can be searched, traversed and exported. It cannot be asked a question and give an
answer. The one place an answer is generated today is the browser export, and nothing there
checks the answer against the corpus.

This RFC proposes an answering surface in four stages. A model writes the route from a
question to a query. The toolchain gathers the evidence, with no model. A model writes prose
that cites the evidence. The toolchain checks the citations, with no model. The two stages
that need no model ship first and are useful alone.

The model holds none of the corpus. It is not trained or tuned on it. A corpus changes at
every commit, and a tuned model cannot say which node a sentence came from.

## Problem

Every figure below was read from the tree at `efde7c2b` on 2026-12-23.

### The read surface has every ingredient and no composition

The MCP contract in [`tools.json`](../../yidam/sdks/parity/mcp/tools.json) has 20 tools. Seven
of them return evidence for a question, each of one kind:

| Tool | What it returns |
|---|---|
| `covers` | whether the corpus has words for the question |
| `retrieve` | passages ranked by similarity fused with keyword rank |
| `query`, `paths` | the nodes a typed path reaches |
| `claims` | assertions, each at `verified`, `inference` or `open` |
| `pack` | a query's answer as prose, filled to a token budget |
| `search_sources` | what a source pack holds under a name |

No command or tool joins them into the evidence for one question. A client that wants an
answer calls several of them and writes the join itself. A frontier model does that well. A
small model does not, and a person at a terminal cannot do it at all.

### One surface already generates, and nothing measures it

`export --format web` writes a browser agent that runs WebLLM. Its default model is
`Llama-3.2-1B-Instruct-q4f16_1-MLC`, set in
[`export_web.rs`](../../yidam/cli/src/cmd/export_web.rs). The function `askQuestion` in
[`main.js`](../../yidam/cli/assets/web/main.js) is the whole of it:

- It scores every row by cosine and takes the top five. That is not the fused ranking
  `retrieve` serves.
- The prompt carries each row's label and text. It carries no claim, and so no standing. An
  `[open]` claim reaches the model as a plain sentence.
- The answer is printed as it arrives. Nothing reads it back against the five rows.
- No file under `yidam/cli/tests` or `yidam/web` names WebLLM.

So the shipped generation path can state an open question as a finding, and no test would
notice.

### Rules and calculators cannot be reached from a question

A tier, a count or a verdict is computed by Rego or Gluon, through `run` and `intersect`. The
results are committed as computed signals and landed records. A model asked for one of them
has only prose to read it from, and a 1B model asked to compute it will produce a number.
#2623 records that no MCP tool reaches `intersect` at all.

### Nothing scores an answer

`yidam bench` scores retrieval against `.yidam/bench/goals.yml`. Of the eleven example corpora,
only `examples/streamflow` has one. No corpus has a question set that says what a correct
answer cites, or which questions the corpus cannot answer.

The example corpora could not settle the question even with such a set. They hold between 2
and 13 instance files each: `incidents` and `obligations` hold 13, and `site-controls` holds 2.
`askQuestion` takes five rows. In the largest example that is over a third of the corpus, and
in five of the eleven it is more than half of it. Retrieval cannot miss by much there, so a
comparison between two ways of gathering evidence would measure little. RFC-0022 set
`examples/streamflow` aside as evidence for the same reason.

The test harness has a judge, and it shells out to another vendor's CLI. RFC-0022 declined
that as a gate's dependency, and its reason holds for an evaluation too.

## Proposal

### 1. The evidence object

`yidam answer --plan "<question>"` prints the evidence for one question as JSON. It runs no
model and writes nothing.

#### 1.1 Shape

| Key | What it holds |
|---|---|
| `question` | the text asked |
| `corpus`, `commit`, `indexed_commit` | what was read, as `retrieve` reports them |
| `covers` | the `covers` answer for the question |
| `route` | how the nodes were reached: `retrieve`, or a `query` and its text |
| `items` | the evidence, each with a handle `e1`, `e2`, … |
| `omitted` | what the budget left out, counted by kind, as `pack` accounts for it |
| `review` | for each node an item names, whether it is owed a re-read (§1.6) |
| `digest` | the SHA-256 of the object's canonical form, without `review` |

An item is one of four kinds:

- `passage`: a node's id, label and one passage of its text.
- `claim`: a claim's text, its node, its standing, and what it cites.
- `value`: a computed signal or a landed `intersect` row, with the record it was read from.
- `source`: a catalog entry a claim in the object cites, with its locator.

#### 1.2 Order of work

1. `covers` runs first, and its answer goes into the object. It never ends the work: the route
   runs whatever `covers` found.
2. The route runs. With no model it is `retrieve`. `--query <text>` gives a typed query
   instead, and §4 has a model write one.
3. Each node reached contributes its best passages and its claims.
4. Each claim contributes the sources it cites.
5. Each node contributes the values committed for it.
6. The object is filled to `--token-budget`, by the rule `pack` already uses.

An object holds no items only where the route reached no node. That is an answer, and §2.2 makes
the composer give it.

**Why `covers` does not stop the work** (changed 2026-12-31). Step 1 used to end there: a question
with no word the corpus names got an object with no items, and so an abstention. That was measured
over the 178 questions of the ten example sets, with `yidam` 0.38.0:

- `covers` matched no word of 7 of the 144 answerable questions. Keyword `retrieve` at k = 5
  returned every cited node for 6 of those 7.
- It matched at least one word of all 34 unanswerable questions.

So on these sets the stop refused 7 questions the corpus answers and caught none that it does not.
On the derived corpus of #2638 it would have fired on none of 67. `covers` reads names and not
prose, and its own contract calls it advisory. An unmatched word is still worth showing, because it
is the term to rephrase or the gap to report.

**What this gives up.** Vector search returns its nearest rows however far they are, so an object
built with an index is almost never empty. `answered-from-nothing` in §2.2 will seldom fire, and
abstaining is left to the composer. Phase 0 already measures how often it does.

#### 1.3 A value is read, never computed

`answer` runs no calculator, rule or connector. A run is a commit somebody can refuse, and an
ask writes nothing. So a value in the evidence is one a `run` or `intersect run --land`
already committed. Where a node has a calculator and no committed value, the object lists the
capability under `omitted` as `not-run`.

#### 1.4 Degradation

`--plan` follows `retrieve`. With no index it ranks by keyword and reports the
`degraded_reason` that `retrieve` reports. It adds no value to that vocabulary.

#### 1.5 Over MCP

One read tool, `evidence`, returns the same object. No `answer` tool is proposed. An MCP
client is already a model, and what it lacks is the join.

#### 1.6 Whether a node is owed a re-read

Added 2026-12-31. A claim's standing says how well it was supported when it was written. It does
not say that the source has since been replaced. `yidam due` knows that, and no tool in the read
tiers says it. `cycle` does, and it is served only where the `act` tier is.

`review` holds one row per clock for each node an item names. Two of `due`'s clocks name a node of
this corpus as the thing to re-read, and the rows are theirs:

| Clock | What it says of a node |
|---|---|
| `superseded` | it cites a source that has a newer version, or rests on a node that does |
| `dates` | a date it carries falls inside the declared window |

Each row carries `clock`, `state` and `reason`. The reason names the source and the days since it
changed, or the property and its date. `state` is one of five:

| State | When |
|---|---|
| `due` | the clock's interval is declared and the node is past it |
| `pending` | a source changed, and the interval has not run out or none is declared |
| `clear` | the clock read what it needed and does not name the node |
| `unset` | the corpus declared nothing for this clock to read, or declined it |
| `unknown` | the clock could not read: no git history, or a node from another corpus |

`unset` and `unknown` are never written as `clear`. A reader who is told nothing is owed would
take it that somebody looked. `superseded` measures with no interval declared, so only declining it
makes it `unset`.

- **It is not a grade.** `due` means a node is owed a look, and not that it is wrong. No item is
  dropped, ranked lower or marked incorrect for its state, and §2.2 has no rule that reads it.
- **`clear` is not a promise that the node is current.** It says no clock names the node. Today any
  commit that touches a node clears it from `superseded`, a blank line included (#3269). Phase 1
  does not ship `review` before that is fixed.
- **It is outside the digest.** A state changes with the calendar while the corpus stands still. In
  the digest, it would make every saved answer `stale-evidence` on the day an interval ran out.
- **It is printed, not phrased.** The renderer prints `[due]` beside a sentence that rests on such
  a node, as §2.3 prints a standing.
- **The clocks are read, not restated.** The rows come from the readers `due` uses, so the two
  cannot disagree about one node. The `superseded` reader counts the sources whose history it could
  not read, and would have to name them for a node citing one to read `unknown`.

`get_node` gains the same rows under the same key, for a client that never calls `evidence`.
`retrieve` does not. It is the most-called tool, the `superseded` clock reads git history, and the
cost of that on every call has not been measured. Open question 9 asks for the figure.

### 2. The checker

`yidam answer --check <file>` reads an answer and the evidence object it names, and says
whether the answer holds to it. It runs no model and is in the light build.

#### 2.1 The answer format

An answer is a list of sentences. Each carries the handles it rests on, and the digest of the
evidence object is in the header. One sentence kind is reserved: `abstain`, which carries no
handle and says the corpus does not answer.

#### 2.2 What it checks

| Rule | Failure |
|---|---|
| every sentence carries a handle, or is `abstain` | `uncited` |
| every handle is in the evidence object | `unknown-handle` |
| the digest matches the object | `stale-evidence` |
| a number in a sentence appears in an item it cites | `unsourced-number` |
| a quoted span appears verbatim in an item it cites | `misquoted` |
| an object with no items is answered by `abstain` alone | `answered-from-nothing` |

#### 2.3 Standing is printed, not phrased

The checker does not judge whether a sentence hedges enough. The renderer prints the weakest
standing among a sentence's cited claims beside it, as `[inference]` or `[open]`. The model
is never trusted to carry a standing in its own words.

#### 2.4 What a failure does, and what the checker cannot see

A failed check is a refusal. `answer` prints the failures and the evidence, and no prose. It
does not print a weaker answer, which is the rule `bench` follows.

A check gates only the answer it read. It gates no commit and no build, as RFC-0022 decided
for any verdict a model takes part in.

The checker cannot see whether a sentence follows from the item it cites. A sentence may cite
a real passage and misread it. Phase 0 measures how often that happens, against labels a
person wrote.

### 3. The composer

With the `answer` feature, `yidam answer "<question>"` builds the evidence, has a local model
write the answer in the format of §2.1, checks it, and prints it.

- **Local only.** No provider API and no credentials. Weights are downloaded once, as
  `fastembed`'s are.
- **Outside the default set.** The light build gains `--plan` and `--check` and no runtime.
  Without the feature, `answer "<question>"` is refused with the feature named. It does not
  fall back to printing passages.
- **Constrained output.** The model's output is held to the grammar of §2.1, so a sentence
  with no handle cannot be emitted.
- **A witness.** `answer.config.json` records the model's name, the SHA-256 of its weights
  file, the hash of the prompt template, the hash of the grammar, and the decoding
  parameters. `doctor` gains a row that reads it.
- **What the witness does not promise.** Generation is not bit-reproducible across hardware.
  The witness pins the inputs. The evidence digest and the checker's verdict are what a second
  machine can reproduce.

The runtime is not chosen here. Open question 1 says how it is to be chosen.

### 4. The router

A question such as "which gages measure a reach above the dam" is a typed path, and
`retrieve` answers it badly. The router has the model write a `query`.

- The model is shown the ontology and the hits `retrieve` returns for the question. The
  ontology is the class names, their properties and their edges. A hit is a node's id, class
  and label.
- The model's output is held to the query grammar.
- The shipped parser reads it. A query that does not parse, or names a class or edge the
  ontology lacks, is dropped.
- `estimate` bounds it. A query that matches nothing, or more than the budget holds, is
  dropped.
- A dropped query falls back to `retrieve`, and `route` says which was used and why.

**Why the hits are shown** (added 2026-12-30). The ontology says which paths are legal. It does
not say what the nodes are called, so a query written from it alone can be well formed and match
nothing. [One study](https://towardsdatascience.com/llm-written-prolog-knowledge-bases-beat-rag-0968-f1-to-0861/)
had a model write Prolog queries under three conditions. Mean F1 was 0.462 when it saw only the
predicate declarations, 0.633 when it could search the facts, and 0.666 when it saw all of them.
That was a frontier model and another query language. The figures are read from the author's
article and were not checked against the paper. They are a reason to test the choice here, and
they do not settle it.

Phase 4 therefore runs the router twice on the same questions, with the hits and without them.
If the hits do not raise the share of questions whose query reaches the cited nodes, they are
removed and the model is shown the ontology alone.

The router is the stage a small model is least likely to do well. It is a separate phase so
that it can be left unbuilt.

### 5. The browser agent

`askQuestion` is replaced by the same four stages. It builds the evidence object from the
bundle, uses the prompt and grammar the witness names, and runs the checker before it prints.
Open question 4 asks what that costs in parity functions.

### 6. What an ask records

`serve` records an `evidence` call as it records `retrieve`, with the digest and the handles
returned. [RFC-0095 §7](0095-what-was-asked-for-and-is-not-modeled.md#7-which-calls-reached-a-node)
says what the serve record names (#2303), and this adds no second record beside it.

## What this does not touch

- **The corpus.** An answer is a read. It is never committed, and it is not knowledge.
- **The index.** `index build`, `corpus.arrow`, `embed.config.json` and the remote index are
  unchanged.
- **`retrieve`, `query`, `pack` and `claims`.** Each keeps its contract. `evidence` calls them.
  `get_node` gains one key (§1.6).
- **`due`.** Its clocks, intervals and states are unchanged. §1.6 reads them.
- **Runs.** No calculator, rule or connector is executed by an ask.
- **`doubt` and `propose`.** A reader who finds an answer wrong already has `doubt`.
- **Training.** No per-corpus fine-tune, adapter or distilled model is proposed.

## Migration & compatibility

Nothing moves while this is a Draft. When built, each piece is additive: a command, a tool,
an optional bench file, and a feature outside the default set. A corpus that never asks is
unaffected. The browser agent's chat panel changes behaviour in phase 5, and that phase owes
an upgrade note.

## Alternatives considered

- **Fine-tune a small model on each corpus.** Declined. The model is stale at the next commit.
  It cannot attribute a sentence to a node, so no checker is possible. A corpus with private
  paths would ship them inside weights.
- **Call a remote model.** Declined by RFC-0022, for the CLI. A client that wants a frontier
  model has one already, and `evidence` serves it.
- **Have a model judge the answer.** Declined. It is RFC-0022's pass 4 again, and a judge
  that moves with its model measures nothing.
- **Improve retrieval only, and leave answering to clients.** This is phases 1 and 2, and it
  may be where the work stops. The roadmap is ordered so that it can.
- **Let the model call the tools itself.** Declined for a small model. Seven tools and a
  multi-step plan is the task frontier models are used for. The join is deterministic, so the
  toolchain does it.
- **Route by matching names, with no model.** Declined on the first measurement below.
- **Add each hit's linked nodes to the evidence.** Not proposed. The second measurement below does
  not support it at the size of corpus this is for.
- **Grade the evidence as correct or incorrect.** Declined. The inputs offered for a grade are a
  retrieval score and a clock. The contract refuses a score threshold on `retrieve`, and §1.6 says
  what a clock can mean.

### Two measurements, 2026-12-31

Both were run with `yidam` 0.38.0 and keyword `retrieve`, since neither corpus set holds an index.
Neither asks a model anything. The scripts are not in the tree. The questions are the ten example
sets at `49602e470` and the derived corpus's set at traffic-design `1c1e2bf7`.

**A router that matches names.** It counts the node names and class names that appear in the
question. Two or more is multi-hop, one is a single lookup, and none falls back to search. None and
no word matched by `covers` goes to the model with no evidence.

| Over the example sets | Result |
|---|---|
| multi-hop questions routed as multi-hop | 5 of 39 |
| multi-hop questions routed as a single lookup | 16 of 39 |
| unanswerable questions sent to the model with no evidence | 0 of 34 |
| answerable questions sent to the model with no evidence | 6 of 144 |

The 6 are among the 7 of §1.2. The seventh names a node, so it was routed as a lookup.

A second implementation, written without sight of the first, gave the same four figures. It then
trained a classifier on nine corpora and scored it on the tenth, for each of the ten. That found 20
of the 39 multi-hop questions and called 30 others multi-hop.

These sets are hard on such a router by design. Their questions avoid the node's own words, and
their unanswerable questions are near misses. The figures say what it does with a paraphrase, and
not what it would do with ordinary traffic. Neither implementation tried matching a question to a
calculator.

**Following links from the best hit.** The nodes within one or two links of the first hit are put
ahead of the other hits, and the list is cut to the same length. A question counts where every node
it cites is in the list.

| Over the example sets, 5 nodes | All 144 | Multi-hop, 39 |
|---|---|---|
| keyword `retrieve` | 112 | 16 |
| one link | 120 | 23 |
| two links | 123 | 25 |
| one link, with the links shuffled (mean of 200) | 103.3 | 12.0 |

| Over the derived corpus, 58 answerable questions | 5 nodes | 10 nodes | 20 nodes |
|---|---|---|---|
| keyword `retrieve` | 53 | 54 | 56 |
| one link | 49 | 55 | 58 |
| two links | 49 | 53 | 55 |
| one link, with the links shuffled (mean of 30) | 42.0 | 50.6 | 54.6 |

The second implementation gave 124 and 27 for two links over the example sets, and the same figures
for the other two rows it ran. The difference was not traced.

The links carry something, since shuffling them does worse. But the example corpora hold 5 to 13
nodes, and two links from the first hit reach 61% of one on average. On 783 nodes both variants
lose four questions at 5 nodes. One link then gains one question at 10 and two at 20, and two links
gain none at either. Starting from the first three hits instead gave 55 at 5 nodes. That was the
best of several variants tried on one set, so it is not evidence.

**What would reopen it:** the same comparison with a vector index, or on a second large corpus, with
the variant named before it is run. The derived set has now been used to compare ways of retrieving,
so it is no longer unseen for that purpose.

## Roadmap

Each phase is one issue under #2636, filed when this RFC is accepted.

| Phase | What ships | Model |
|---|---|---|
| 0 | `questions.yml` for the example corpora and a derived corpus, and three baseline arms | to baseline only |
| 1 | §1: `answer --plan`, the `evidence` tool, and `review` on both it and `get_node`, after #3269 | none |
| 2 | §2: `answer --check` | none |
| 3 | §3: the composer, the feature, the witness, the `doctor` row | local |
| 4 | §4: the router | local |
| 5 | §5: the browser agent | local |

**Phase 0's question set.** Each question names its kind, the handles a correct answer cites,
and for a numeric question the value. The kinds are lookup, multi-hop, numeric,
standing-sensitive and unanswerable. The set is committed before any arm is run, by
`goals.yml`'s first rule.

**Phase 0's corpora.** The set covers at least one derived corpus in which five rows are a
small share of the nodes. The example corpora may join it, and their rows are reported apart.
No falsifier below is read from the example corpora alone.

**Phase 0's arms.** Arm A is `askQuestion` as shipped. Arm B is the same model given the
evidence object. Arm C is arm B with the checker's refusals applied. Phase 0 needs a
throwaway build of §1 and §2 to run B and C, and it is not merged.

**Phase 0's measures.** A person labels each sentence as supported by what it cites or not.
The measures are the unsupported-sentence rate, the rate of correct abstention on
unanswerable questions, the rate of open claims stated without their standing, and exact
match on numeric questions.

**A fifth measure, added 2026-12-30:** the rate of abstention on answerable questions. Each
measure above is reported beside it, with the number of questions the arm answered. An arm that
always abstains scores perfectly on the unanswerable questions and states nothing unsupported, so
those two measures cannot be read alone. Arm C's refusals are counted apart from its abstentions.

This measure was added after the arms had run once, and because of what that run showed. In
[#2638](https://github.com/rigpai/yidam/issues/2638), arm B abstained on all 9 unanswerable
questions and on 36 of the 59 answerable ones. It is reported, and no falsifier below reads it.

## Falsifier

- Arm B does not lower the unsupported-sentence rate below arm A's. Then the join is not what
  a small model lacks, and phases 3 to 5 are withdrawn.
- The checker passes most of the sentences a person labelled unsupported. Then §2 is a format
  check and not an evidence check, and it must not be described as the second.
- Arm C refuses most answerable questions. Then the refusal rule costs more than it protects.
- On multi-hop questions a routed query is right less often than `retrieve`. Then phase 4 is
  withdrawn and §4 is removed.

## Open questions

1. **Which runtime carries the composer?** Three candidates: the ONNX Runtime `fastembed`
   already links, a second in-process runtime, or a loopback endpoint the user runs. The
   decision needs a spike that counts marginal packages and binary size, as the Gluon
   embedding was measured before RFC-0042. A loopback endpoint also needs a ruling on whether
   it buys the network.
2. **Which weights may a corpus pin?** `deny.toml` holds crates to a licence list. Nothing
   holds model weights to one. The fastembed models are pinned today with no such rule.
3. **Is the checker an MCP tool?** A client that composes its own answer could ask whether it
   holds. That adds a second tool, and #2405 is measuring whether the seventeen read tools are
   already too many.
4. **What does phase 5 cost in parity?** The browser needs the evidence builder and the
   checker in TypeScript. Claims are read by Rust today. A parity function is twelve
   registrations, and two may not be worth one chat panel.
5. **Does `evidence` reach an installed dependency?** `retrieve` reads `tonpa.arrow` and
   `query` has `--across`. A foreign node's claim has a standing its own corpus gave it, and
   RFC-0019 bounds what may be said of it.
6. **Does a recurring refusal become a proposed open question?** #1909 did that for empty
   answers. A question the checker refuses many times is the same signal.
7. **Is a task adapter ever in scope?** If phase 0 shows a 1B model cannot hold the answer
   format even under a grammar, one adapter trained on the task and shipped with yidam is a
   different thing from a per-corpus tune. It is not proposed here.
8. **Which derived corpus carries phase 0, and where do its questions live?** A question
   set names nodes, so it may have to stay in the repository it was written for. #2638 decides
   this before the set is written.
9. **What does `review` cost a server?** The `superseded` clock runs `git log` over the catalog. A
   server could read it once per commit and keep it, as the answer moves only with a commit or a
   day. Phase 1 measures it on the derived corpus. If a kept reading is cheap, `retrieve` could
   carry the rows too.
