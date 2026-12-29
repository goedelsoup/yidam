# RFC-0029 — A write is a capability a server declares, not a transport it happens to have (the MCP write tier)

- **Status:** Accepted
- **Track:** I24
- **Relates to:**
  - RFC-0005 (the frozen contract this changes on the record; `tools.json` is the canonical list and this RFC's build bumps it)
  - RFC-0020 (whose recorded decline of an MCP `propose` tool this amends rather than overrides — see §7)
  - RFC-0026 (whose open question 2 this answers, and whose run invariant is what makes answering it safe)
  - RFC-0027 (the projection this must not collide with on a contract version, and the corrected form of the #426 constraint)
  - RFC-0017 (the assertion surface)
  - RFC-0018 (the query surface). Both set the precedent for a contract change — one RFC plus a `tools.json` bump.
- **Versioning layers touched:** **none in this PR — this is the decision, not the build.** Once
  accepted, the build under this RFC touches SDK+parity (`mcp/tools.json` gains the `act` tier and
  capability; new conformance cases) and tooling (the Rust CLI implements it). See §5 for the
  version this change takes and the ordering with RFC-0027's `profiles` change.
- **Parent epic:** #460 — this RFC is the **decision half of #474**, detached from its build half
  (#472 → #473 order it; nothing here waits on them). It also unblocks **#576** (§3) and gates
  **#429**'s consolidation (§2).
- **Downstream reference case:** none yet — `examples/streamflow`, by construction, when the build
  lands.

> **Amended 2026-09-05.** §2.2 states a criterion — *does a git author identity exist* — and then
> uses a transport as its proxy: *stdio, not HTTP*. #608 is the first surface where the two come
> apart, and it shows §6's supporting claim to be false as written: the two readings do not
> "license identical surfaces" until #427 lands, because `yidam edit`
> ([RFC-0030](0030-standalone-editor.md)) divides them today with no #427 anywhere in it. **The
> criterion governs; the transport was evidence for it, never the rule.** A loopback server
> started by the corpus's owner MAY declare `act`; a server reachable from another machine MAY
> NOT, and that arm of §2.2 is unchanged — #427 remains the shared prerequisite of #429 and the
> remote arm. The four clauses an implementer checks, three of them detectable and the fourth
> honestly not, are in §2.2 under **The criterion, not the transport**.

> **Amended 2026-09-21, building the tier (#474).** §2 decided the tier, the identity gate and
> the membership, and said nothing about what a write does to the server's **corpus snapshot** —
> which contract 0.9.1 fixes at startup, in a sentence nine fields of `ServerState` cite. The
> gap was found while scoping the build and answered by the repository owner on 2026-09-18: **a
> write invalidates and reloads.** One corpus answers throughout a connection, and #474's
> read-act-read loop closes within one session. §2.6 carries the decision, the two options
> declined, and — because building it turned up something the decision was premised on and did
> not hold — what the reload actually changes today, which is nothing. §2.5's ordering
> expectation is also stale and §2.6 records the number the claim-at-landing rule gives.

> **Amended 2026-11-05, the scaffold's default (#1444).** Epic #1438's owner decided that a new
> scaffold turns `act` on. §2.2's clauses make `act = true` refuse the whole server where no git
> author identity resolves, so a default of `true` would stop every read in a fresh clone that
> has not set `user.name`. The owner chose a third value instead: **`act = "when-identity"`**
> serves the tier where clauses 1 and 3 hold and **withholds** it, with the failed clause stated,
> where they do not. An explicit `true` keeps the strict refusal. §2.2 carries the definition under
> **A conditional declaration**. That answers the open question *one `act` tier or two?*: one.
> The conditional value withholds the whole tier or serves the whole tier. It does not split it.

> **Amended 2026-12-04, the remote write path (#429).** #429 asks for `act` on a server another
> machine can reach. It is blocked on #427 and it stays blocked: clause 3 is unchanged. Two of
> its items do not wait on #427's answer, and the repository owner decided both on 2026-12-04.
> **The branch keeps the name `propose/<head>`, and the second write to it refuses.** **A remote
> server that writes mounts no write key. It drafts the commits, and the lander pushes them.**
> The two decisions meet at one rule: the ref is created only where it is absent. Nothing here
> is built. §2.2 carries both under **Off loopback: one branch, and the lander pushes**.

> **Amended 2026-12-05, clause 1 reads the committer (#2202).** §2.2 says the person is the
> committer, and clause 1 asked whether git could name an *author*. Every commit a tool writes
> names the tool as its author and takes the committer from git. So the check passed a
> checkout that could not write, and refused one that could. **Clause 1 is whether a git
> committer identity resolves.** The earlier notes above say "author" as they were written.

> **Amended 2026-12-06, the tier's second write (#2304).** The tier held one tool that writes,
> `propose`, and one that reports, `cycle`. [RFC-0088](0088-a-reader-records-a-doubt.md) adds a
> second write, **`doubt`**: one `open:` commit holding a reader's words about one node. It is
> served and withheld with the tier, under the same four clauses, and it reloads the snapshot
> as §2.6 requires. Its branch is `propose/doubt/<head>`, which joins the namespaces Decision A
> lists as taken. Decision A's sentence "`propose` takes `dry_run` and nothing else" stands: the
> reader's words are an argument of the other tool, and they never reach `propose/<head>`.
> Where this RFC says "the write tools" or "a write", read both.

> **Amended 2026-12-23, how a draft reaches the lander (#429).** The repository owner chose the
> second shape §2.2 left open: a scheduled run sweeps the drafts that are pending. Nothing gains a
> Kubernetes permission. **A draft waits in a part of the vault that can be listed, and the sweep
> is `cluster land --drafts`.** §2.2 carries the shape, and what was turned down for it, under
> **Where a draft waits, and how it stops waiting**.

> **Amended 2026-12-23, the server's half (#429).** Both halves are built. **A server started with
> `--drafts` may declare `act` off loopback.** Clause 1 is then asked of each caller and not of the
> checkout, clause 3 is lifted, and clause 2 stands. `propose` gains a `draft` field and a `draft`
> argument, and `doubt` stays local. This is contract 0.63.0. §2.2 carries it under **The server
> that drafts**, and says where it departs from what was written before.

## Summary

RFC-0005 froze thirteen MCP tool names and every one of them reads. #474 states the consequence:
*the agent that can be told a source expired cannot do the one thing that discharges it, and the
layer is worth a great deal less behind a shell prompt.* Adding the first write-capable tool is a
contract change, not an addition, and #474's own instruction is that it be argued on the record
before code. This RFC is that argument. It decides four things and coordinates a fifth:

> A write-capable tool lives in the **same tier mechanism** the contract already has — a
> capability-named tier, refused in the frozen `capability-not-supported` shape — under **two
> declaration rules the read tiers do not carry**: the capability is **opt-in, never inferred**
> from what the server could do, and it is **declarable only where a git author identity exists**
> — stdio/local today; HTTP only after #427 supplies an author.

The second rule is the sentence the record has been missing. It makes this RFC **compose with**
epic #420's D2 (*"propose opens only once an author exists, so #429 stays blocked"*) instead of
silently overriding it: D2's phase boundary becomes a declaration rule of the contract itself, and
#427 is recorded as the shared prerequisite of #429 and this RFC's HTTP arm.

Every recommendation here is reversible at review, and each section says what reversing it costs.

## 1 — The venue, corrected

#474's definition of done says the decision *"lands in RFC-0025 (or an amendment)"*. RFC-0025 is
the quality-surface RFC — *the instrument, turned around* — and it declares **no MCP contract
change**. The number is a fossil: #470's body planned the orchestrator RFC as 0025, and it landed
as RFC-0026, which also declares *"no MCP contract change in this RFC"* and carries the tier
question as its open question 2. RFC-0020's alternatives run the other way — it declines an MCP
`propose` tool outright, with reasoning. So the amendment set was ambiguous across four documents,
the issue thread where the argument was supposed to happen has zero comments, and #576 declined a
CLI-only fallback specifically to wait on a decision nobody owned.

The precedent for where a contract change lands is RFC-0017 and RFC-0018: **one RFC per contract
change, plus a `tools.json` bump** — never an edit to RFC-0005's prose, which has not tracked the
contract's growth from four tools to thirteen and is not the canonical list (`tools.json` says of
itself: *"this file is the only place the list lives"*). The decision therefore lands **here**, and
the four documents it touches are amended with dated blocks in the same change (§7), so nothing is
overridden off the record.

## 2 — The decisions

### 2.1 Tier placement: the same mechanism, with opt-in declaration

**The question** (#474, verbatim): does a write-capable tool live in the same tier, gated by a
declared server capability — the pattern `refuse_unbacked` in `cmd/serve/tools.rs` already
implements — or in a separate tier a server opts into?

**The case for a separate tier** is that writes differ in kind, not degree. A read tier's absence
is a statement of *ability* — a projected mirror carries no live git refs, so it cannot back
`neighbors`-over-HEAD and says so. A write tier's absence is a statement of *permission*: the
deployment will not, which is a policy, and folding policy into an ability vocabulary invites a
server to "discover" it can write. A separate mechanism would make the difference structurally
impossible to blur.

**The case for the same tier** is that the mechanism is already exactly right and a second one is
the failure this contract exists to close. `tools.json`'s tiers *are* capability names; `backs()`
checks the declaration; `refuse_unbacked` emits the frozen token — *"capability-not-supported:
`{name}` is served only by a server declaring the `{tier}` capability"* — and #474 itself says
that shape *"should be reused rather than re-invented."* A separate tier needs a second list, a
second refusal, and a second agreement check between flag and tool list; a second freeze is how
three servers ended up sharing one name out of five capabilities.

**Decision: the same tier mechanism, and the difference in kind becomes a declaration rule rather
than a second structure.** The contract gains one tier — recommended name **`act`** — that behaves
like every other tier on the wire (declared in the capability block, absent from `tools/list` when
undeclared, refused in the frozen shape on call) and differs in exactly one place: **an `act`
declaration is opt-in configuration, never inferred.** Every existing tier is declared true when
the server can back it; `act` is declared true only when the deployment explicitly says so, and a
server that could write but was not told to declares false. The separate-tier option's real
content — writes are permission, not ability — is kept; its cost — a second mechanism — is not.

Reversing this at review means specifying the second mechanism: its refusal token, its
declaration syntax, and its conformance harness, none of which exist today.

### 2.2 The identity gate: composing with D2 instead of overriding it

Nothing in #474's body says who authors an MCP-triggered epistemic commit. Epic #420's D2 answers
the neighbouring question for HTTP — *read-only through Phase 2; `propose` opens only once an
author exists, so #429 stays blocked* — and #427's note sharpens it: whichever auth shape is
chosen *"has to answer what identity reaches `propose`, not merely who may connect."* Meanwhile
#460 records that #429 *"overlaps #474 and should be resolved with it rather than twice."* The
record holds both positions and no sentence joining them; `serve-http` ships in the default
feature set, and a hand-added claude.ai connector offers auth **"None"** — so a write tier landed
without the joining sentence becomes URL-reachable with no author, and the git history that *is*
the knowledge graph records what a process did rather than who decided it.

**Decision — the composition sentence:**

> The `act` capability is declarable only where a git author identity exists. Over stdio that
> identity exists today: the server is a subprocess of a person's shell inside their checkout, and
> `propose`'s author/committer split (RFC-0020, RFC-0026 §5 — *"the tool drafted and a person ran
> it"*) already records them. Over HTTP no author exists until #427 lands in a shape that yields a
> **stable subject claim** mapped onto a committer identity — so an HTTP server MUST NOT declare
> `act` until then, and **#427 is the shared prerequisite of #429 and this RFC's HTTP arm.**

This is D2 made contract rather than phase: instead of one epic holding the write path closed by
sequencing, the contract holds it closed by declaration rule, on every transport, for every
server, including ones this repository did not write. #429 then stops being a second answer to the
same question — it becomes the HTTP instance of this rule, resolved with #474 as #460 already
intended. What this deliberately does **not** decide is the shape of the remote author itself
(registry row vs verified subject claim); that argument opens when #420's Phase 3 is actually
taken up, and it belongs to #427.

Reversing this at review means either opening HTTP writes with the server as author — which #429
rules out on the system's own terms (*"authorship is not metadata in this system"*) — or
re-blocking the whole tier on #427, which parks stdio-local writes on a question they do not have.

#### The criterion, not the transport *(decided 2026-09-05)*

The decision above states a criterion and, in the same breath, a proxy for it. The criterion is
*does a git author identity exist*. The proxy is *stdio, not HTTP*. §6 declines a transport gate
on exactly this ground — it *"hard-codes today's accident (stdio implies a local person) into the
contract"* — and then rests on the claim that the two readings *"license identical surfaces"*
until #427 lands. **That claim is false, and #608 is the counterexample.** `yidam edit`
(RFC-0030) is HTTP, and it is also a process a person started from their own shell, inside their
own checkout, bound to loopback, serving a page to a browser on the same machine. Every clause of
the stdio justification holds and only the socket differs — so the two readings diverge here,
today, with no #427 in the picture.

**Decision: `act` is gated on the criterion; the transport is evidence for the criterion, never
the rule.** A loopback server started by the corpus's owner MAY declare `act`. A server reachable
from another machine MAY NOT until #427 supplies an author, exactly as written above.

This RFC already argues this way about the neighbouring case, which is why the amendment is a
sharpening rather than a reversal: both the paragraph above and §6's third alternative decline to
re-block the tier on #427 because that *"parks stdio-local writes on a question they do not
have"* — and a loopback editor does not have that question either. Reading the proxy as the rule
parks it there anyway, one transport later.

**What an implementer checks.** Four clauses, of which the fourth is the honest one:

1. **A git committer identity resolves** for the serving process, in the corpus it serves —
   the one value a tool's commit takes from the checkout (amended 2026-12-05, #2202).
   Detectable, and it is the criterion stated literally rather than by proxy. A checkout with
   no committer cannot declare `act` on *any* transport, stdio included: the clause §2.2
   always meant and never wrote as a check.
2. **The declaration is configuration, never inference** — §2.1's rule, unchanged and
   load-bearing here. A server that satisfies clause 1 and was not told to write declares
   `false`.
3. **Every listening socket the `act`-declaring server holds is loopback** — `127.0.0.1` or
   `::1`, and nothing else. Detectable at bind time. This is what separates *this machine* from
   *another machine* without inventing an authenticator, and a server that declares `act` on a
   wider bind fails at startup, in the shape §5 already specifies for the HTTP arm: an error,
   not a silent downgrade. A server that declares no `act` binds as it does today; this clause
   constrains the declaration, not the transport.
4. **That the peer is the person clauses 1–3 describe is a declaration the operator makes, not
   something the server detects.** This is worth stating plainly, because clause 3 reads like a
   security boundary and is not one. Over stdio there is no gap to declare across: the transport
   has exactly one peer and it is the process that started the server, so *who is calling* has
   no second answer. Every socket transport has an unbounded peer set — anything on the host
   reaches loopback, and an operator who wants `serve --mcp --http` reachable puts a tunnel or a
   proxy in front of it ([MCP server](../mcp-server.md#a-bearer-token)), which republishes a
   loopback port off-machine by design. So a socket server's `act` declaration asserts something about its
   deployment that it cannot verify from inside. That is not a defect introduced here — it is
   what clause 2 already was. `act` is configuration precisely because the fact being declared
   is not observable.

**What this does not license.** Not an `act` declaration standing in for #427's answer: a tunnel
in front of a loopback server is the remote case wearing clause 3's clothes, and an operator who
builds one and declares `act` is asserting something false. Not a new authenticator either —
this decision adds none, and clause 3 is the whole of what the server can see. And not a second
route into the tier: the loopback surface serves the same operations through the same
`super::handle` seam, per RFC-0030.

Reversing this at review means the proxy binds as written, `yidam edit`'s Phase 3 blocks on #427,
and a loopback editor waits on a remote-authorisation question it does not raise. RFC-0030's open
question and #608's schedule table both name that cost.

#### The subject exists; the author does not yet *(noted 2026-12-04)*

#427 has landed as a resource server, and only that. `serve --http --oauth <file>` verifies an
identity provider's access tokens. Each request carries the token's `sub` to the dispatcher.
`[serve.oauth.authors]` in `.yidam/config.toml` maps a subject to a committer. That is the
**stable subject claim** the composition sentence asks for, mapped as it asks.

Clause 3 is unchanged. A server off loopback still may not declare `act`. A verified, mapped
subject is necessary for a remote author, and not sufficient. The write path is #429, under
**Off loopback: one branch, and the lander pushes** below. The refusal now names which of the three is missing: a subject, a mapping, or #429.
*(Since 2026-12-23 the third is `--drafts`: see **The server that drafts** below.)*

#### A conditional declaration *(decided 2026-11-05)*

Clause 3 says a failed condition is "an error, not a silent downgrade", and that stays true of
`act = true`. A person who wrote `true` asked for the tier, and a server that started without it
would answer their question wrongly. A scaffold's default asks something different: *serve the
tier wherever this checkout can author it.* For that question, refusing to serve reads would be
the wrong answer.

**Decision: `[serve] act` takes three values.** `false`, or an absent key, declares nothing.
`true` declares the tier, and the server refuses to start where clause 1 or clause 3 fails.
`"when-identity"` declares the tier on the same two clauses, and where one fails the server starts
with the read tiers only. It then:

- declares `act: false` in the handshake and leaves `propose` and `cycle` out of `tools/list`;
- prints, at startup, which clause failed and how to satisfy it;
- appends that same sentence to every `capability-not-supported` refusal of an `act` tool.

The downgrade is therefore never silent. The reason is in the banner and in each refusal, and a
client reads it in the frozen refusal shape. The value is named for clause 1, the common case, and
also covers clause 3, so a derived repository served on `0.0.0.0` keeps its reads.

Clause 2 is unchanged. `"when-identity"` is still configuration: the corpus's own file says it,
and a server that was not told so declares `false`. Clause 4 is unchanged too. The decision is
evaluated once, at startup, and a reload after a write keeps it.

New scaffolds write `act = "when-identity"`. An existing repository keeps whatever its file says,
and no migration rewrites it.

The contract states clause 3's refusal as a MUST, so this is a contract change. It is an additive
minor, 0.32.0: it permits a server a behaviour, and the refusal shape a client branches on does not
move.

#### Off loopback: one branch, and the lander pushes *(decided 2026-12-04)*

#429 lists what a server off loopback needs before it may write. The first item is #427's
identity, and this section does not touch it. The next two are a rule for two authors at one
HEAD, and a path by which the branch reaches the remote. Neither depends on which subject #427
yields. Both are decided here, so the build that follows #427 does not argue them again.

**Decision A: the branch keeps its name, and the second write refuses.** `branch_for` in
`yidam/cli/src/cmd/propose/write.rs` names the branch `propose/<head>`, from HEAD alone. Two
remote authors at one HEAD write the same branch. #429 offers two repairs: put the subject in
the name, or have the second write refuse. The second is chosen, for four reasons.

- **A second branch would be a copy.** `propose` takes `dry_run` and nothing else. It drafts
  from HEAD and the server's own findings, so two authors at one HEAD draft the same proposals.
  Their commits differ in the committer line and in nothing a reviewer reads. A branch per
  author hands the reviewer two branches with one content, and each counts against
  `[cluster] max_open_proposals`.
- **The name is read as written.** `run`'s proposal route and the lander both write
  `propose/<head>` through `branch_for`. A run reads the branch back to tell a result it has
  proposed from one it owes, and `cluster admit` fetches `propose/*` for the same reason.
- **The namespace below it is taken.** `propose/gather/`, `propose/import/` and
  `propose/elector/` belong to other writers. A subject in the name needs a rule that keeps it
  clear of all three. *(Since 2026-12-06 `propose/doubt/` is a fourth, under RFC-0088.)*
- **The name is not where authorship lives.** The decision at the head of this section puts the
  person on the commit, as committer. The first author is on the branch's commits already.

The second caller gets the answer a caller at a proposed HEAD gets today: the branch exists,
here is the range to review, and replacing it is a person's act. The wire tool gains no `force`.

**The refusal has to be the write.** Today it is a check made before the write. `write()` asks
whether the branch exists, builds the commits, and then updates the ref with no expected value.
Two processes at one HEAD both pass the check and both report success, and the branch holds one
writer's commits (#2201). On one machine that loses a duplicate. Off loopback it is the only
thing standing between two authors. So the rule for `propose` is: **the ref is created only
where it is absent, and that compare-and-swap is the last step of the write.** `run`'s proposal
route and the lander already end in a compare-and-swap, against the tip they read or against no
ref. #2201 builds it for `propose`, and it does not wait on #427.

Reversing this at review means a subject in the branch name. Every reader of the exact name
changes, the three namespaces above need a rule, and the cap counts copies. It also cannot be
built before #427 says what a subject is.

**Decision B: the server drafts, and the lander pushes.** [Cluster runs](../cluster-runs.md)
says *"The lander is the one component that may update a ref"* and *"Only the lander mounts the
write key."* #429 asks what a write-capable remote server answers to that. It obeys it.

- **The server mounts no write key.** It builds the proposal commits in scratch, as a step pod
  does, and hands them to the vault as a bundle with a record. `cluster land` pushes them to
  `propose/<head>`. Both sentences in Cluster runs stand as written, and so does the test that
  tries to break the second.
- **The landing is create-only, and it is never a re-parent.** The lander pushes with a lease.
  For a draft the lease expects no ref, which is Decision A's refusal made by the remote. When
  a step's push loses a race, the lander rebuilds the commit on the new tip, and it commits as
  the pod. A draft rebuilt that way would carry `yidam cluster` as committer, where #427 put a
  person. So a draft lands byte for byte, or it does not land.
- **The lander decides from the commits.** It reads a step's class off the commit and not off
  the record, and a draft gets the same treatment. What it checks on a draft is the build's to
  specify. A draft is not a step's commit: it carries no run receipt, and it may be several
  commits. The lander declines both today. It learns one more kind of landing, as it did for a
  gather.
- **This is not #428's server.** That server serves a pinned bundle. It mounts the vault
  read-only and no key, and it is
  [read-only by construction](../mcp-server.md#serving-a-bundle-read-only-by-construction). A
  server that drafts writes to the vault, so it is a second deployment. It still mounts no key.

Reversing this at review means a write key on the serving pod. Two components may then update a
ref. Both sentences in Cluster runs are rewritten, and the test with them. A pod the network can
reach holds a credential that can push.

**What stays closed.** Clause 3 is unchanged. A server with a socket off loopback may not
declare `act` until #427 supplies the author. Neither decision builds anything, and neither
says what a subject is or how it maps to a committer. Both constrain the build that comes after
#427. The two things they leave to that build are under **Open questions**. *(Answered
2026-12-23, in the two sections below.)*

#### Where a draft waits, and how it stops waiting *(decided 2026-12-23)*

The vault holds an artifact under the digest of its bytes, and every reader already knows the
digest from a committed record. The store is never asked what it holds. A draft is named by
nobody until it lands, so a scheduled run has no digest to ask for. Something has to be findable.

**Decision: a `drafts/` area beside `sha256/`, and it alone is listed.**

| Object | Holds | Written by |
|---|---|---|
| `drafts/incoming/<digest>.bundle` | the commits, as a git bundle | the server, first |
| `drafts/incoming/<id>.json` | the record: subject, base, last commit, bundle. `<id>` is the digest of these bytes | the server, last |
| `drafts/settled/<id>.json` | `landed` or `refused`, with the branch or the reason | the sweep, alone |

A draft is waiting while `settled/` holds nothing under its id. Three shapes were compared.

| | A listed area | One index object at a fixed name | A key derived from each HEAD |
|---|---|---|---|
| **S3, the server** | put in `incoming/`, list and get in `settled/` | get and put on the index, which holds everybody's drafts | put on the key |
| **S3, the sweep** | list and get in `drafts/`, put in `settled/` | get and put on the index | get, and list as well |
| **Two servers at once** | two names, so neither sees the other | a lost update, unless the store has a conditional write | one overwrites the other |
| **A job dying halfway** | the draft still waits, and the next sweep reads what landed off the remote | the same, if the index was not half-written | the same |
| **How a retry stops** | a second object | an edit to the shared object | a second object |
| **What it loses** | nothing | nothing | a draft from a server whose bundle is older than the sweep probes |

The index is turned down because a server that can add its entry can remove another's. The derived
key avoids a listing only in appearance. S3 answers 403 for a missing key where the caller may not
list, so probing needs that permission too. It is the permission `has` already needs there. For
the same reason a read of a draft asks the listing whether the object is there.

**What each principal is given.** The server needs to put under `drafts/incoming/` and to list and get
under `drafts/settled/`, beside the read of its bundle that it has today. The sweep needs to list
`drafts/`, get under it, and put under `drafts/settled/`. Neither is given a delete. On a `file://`
vault the server mounts `drafts/incoming` to write, and the rest as today, read-only.

**The draft's bundle is not under `sha256/`.** A server that could put there could replace the
bytes behind a digest that a pod reads and does not hash again.

**The sweep is the lander.** It is `cluster land --drafts` and not an eleventh command, so *"the
lander is the one component that may update a ref"* stands. It lists, clones the branch, and takes
each draft alone, in a clone of its own. A draft ends one of three ways:

- **Landed.** The commits are on `propose/<head>`, unchanged.
- **Refused.** It is not a proposal, and the reason is recorded. The sweep still succeeds.
- **Left.** The corpus's `max_open_proposals` is reached, or something failed that is not the
  draft. Nothing is recorded and the next sweep tries again. A failure fails this sweep, after
  every other draft has been tried.

**What the lander checks, all of it from the commits.** They are one line of single-parent commits
that leaves the branch at the base. Each is authored by `yidam propose` and committed by the
person `[serve.oauth.authors]` maps the subject to. Each is `open:`, `close:`, `withdraw:` or
`revise:`, changes one file, and does to it exactly what that act does. `open:` adds one finding
record. `close:` removes one. In a decision record nothing else in the file may differ, a
comment in the block of records included (#2963). `withdraw:` deletes a node. `revise:` adds one
declaration to a class. An act the corpus never licensed under `[propose]` is refused. So is a
reader's doubt, which stays local. The record is compared with the commits and never read in their
place. All configuration is the branch's own, at its tip.

**Every draft gets its turn.** One sweep tries at most 200 drafts. It writes the id it is about
to try to `drafts/settled/cursor`, and the next sweep goes on from the id after it. So drafts that
fail every time, or one that kills the pod, do not keep the rest from being tried.

**A sweep that dies, and two at once.** The push creates the branch or fails, so neither can move
one. A sweep that died after its push left its own commit on the branch. The next one finds it
there and records that it landed. One interval stays open. If a person deletes the branch between
that push and that record, the next sweep puts it back once.

**What a compromised server can do.** It can draft as any person the corpus maps, since the lander
sees a subject and never the token that proved it. It can put words of its choosing in a finding
record, or in the description of a relationship it declares, since the lander does not run `lint` again. It can propose withdrawing a node that is
cited. It can flood the area, or leave a bundle that is slow to unpack, and hold other drafts up.
All of it ends on `propose/*`, where a person reads it before anything merges. It cannot push,
reach the branch, change an artifact, or say that a draft landed.

**Cleanup is the store's.** A lifecycle rule on `drafts/` expires both halves, and `incoming/` must
not outlive `settled/`. A record that lost its outcome is waiting again.

Reversing this at review means the other shape: the server submits a landing, and an account the
network can reach may create a `Workflow`. The draft, the checks and the record of the outcome
stay as they are.

#### The server that drafts *(decided 2026-12-23)*

**Drafting is said, and never inferred.** `serve --mcp --http --drafts` is the whole of it. The flag
needs `--oauth` and `--vault-url`, and is refused beside `--profile`. It says how this deployment
writes and never that it may: `[serve] act` in the corpus still does, so clause 2 stands. A server
with the flag and no `act` refuses to start, because one of the two is a mistake.

**The clauses, for a server that drafts.**

- **Clause 1 is asked of each caller.** The committer is the person `[serve.oauth.authors]` maps the
  token's `sub` to. The checkout's own identity is neither needed nor used, and neither is one in
  the server's environment. A caller who maps to nobody reads, and `propose` refuses it. A map with
  nobody in it fails the clause at startup: `act = true` refuses, and `"when-identity"` withholds.
- **Clause 3 is lifted, whatever the bind.** It kept a caller with no name away from a write. Here
  each caller has one, and the server writes no ref for them.

**What it serves is a commit.** A draft is commits onto a base, so the corpus needs history. A
checkout has it, and so does the git bundle `cluster pin` and every landing leave. A `.yiz` does
not and is refused. `serve --bundle` took only a `.yiz` until now, though
[Cluster runs](../cluster-runs.md#serve-what-a-run-landed) told the reader to hand it a landing's
`next.bundle`, which is the git kind. It now takes both. A git bundle served without `--drafts`
withholds `act` under every value of the key, since a branch written in scratch would be lost.

**Nothing is written where the corpus is.** The commits are built in a clone that borrows the
corpus's objects and is deleted after. The served repository gains no ref and no object.

**The answer says where the proposal stands.** This answers the open question below, with the new
field and not the wait. `written` is null, since no branch was written, and `draft` holds the id,
a state of `waiting`, `landed` or `refused`, the branch and commit once there are any, and the
reason for a refusal. The report's own `branch` is only the name a landing would use.

**The caller asks, and is not told.** The server opens no stream, so it cannot say later that a
draft landed. `propose` takes `draft: "<id>"`, drafts nothing, and answers for that id. A fourth
write tool was turned down: it would be a tool whose whole input is another tool's output. An id
nobody drafted reads `waiting`, because the server may list outcomes and not drafts, and the note
beside it says so.

**One draft for each caller at each commit.** A second call would draft the same commits, and the
landing is create-only, so the copy could only be refused. The server remembers the first and
answers for it. It remembers in memory. One that restarted leaves the copy, and the lander
refuses it. A refused draft is answered as refused until the served commit moves or the server
restarts, whatever has changed since on the remote.

**`doubt` stays local.** The lander reads a commit against the corpus, and a reader's words are not
in the corpus to compare. So a server that drafts neither lists nor answers `doubt`, though it
declares the tier that holds it. That is the one exception to a declared tier being served
whole, and the contract names it.

**A dependency that is not installed stops a draft.** Without it every citation into it is a
finding, and the server would propose about its own disk. A pin carries no dependency, so for now a
corpus that declares one drafts from a checkout.

Reversing this at review means dropping one flag. The lander's half stands without it.

### 2.3 `cycle` joins the `act` tier

#576's `yidam cycle` is a read-only report — *"cycle itself authors nothing at all — it reports"*
— and it is blocked on this decision deliberately, because a cycle report shipped as an MCP tool
today would be *"a fourteenth read-only tool telling an agent what to do next while it still
cannot act."* #576 forswore a competing answer, but a narrow settlement of the write question
alone would still leave nobody having said where a read-only report **addressed to acting agents**
sits.

**Decision: `cycle` joins whichever tier the write tools receive — the `act` tier as recommended
above.** The tier's meaning is thereby *addressed to an agent that can act here*, not *performs a
write*: a server that declares `act` serves the actions and the report that orients them; one that
does not serves neither, and an agent never reads "here is your next act" from a surface where it
cannot act. This is recorded here precisely so that this RFC's settlement **mechanically unblocks
#576** — no residual placement call remains for that issue to make or renounce.

Reversing this at review — `cycle` into a read tier — is cheap and coherent (it reads), at the
cost of reopening #474's complaint one tool later.

### 2.4 The #426 constraint, restated in its corrected form

#474 and RFC-0026's open question 2 both carry the constraint in its retracted form: the ChatGPT
connector requires (or "wants") two specific tool names against RFC-0005's thirteen, and the write
tier must not make that worse. RFC-0027 corrected the premise — *"the exclusivity was mine, not
the vendor's"* — and replaced it with the mechanism this RFC inherits: **a profile is a projection
of the canonical list**, serving exactly what it names and refusing canonical names with
`not-in-profile`.

Restated under the correction, the constraint discharges rather than binds: the `openai` profile
projects `search` and `fetch` and nothing else, both read-only by the vendor's own requirement, so
a canonical list that grows an `act` tier changes **nothing the profile serves** — the projection
simply does not name the new tools, exactly as it does not name eleven of the current thirteen. A
write tier plausibly cannot worsen #426 at all. The clause survives only as a conformance
obligation the build inherits: a profile case asserting the projection is unchanged by the tier's
presence, and that a profiled server refuses `act` tools with `not-in-profile` like any other
unprojected canonical name.

### 2.5 Contract-version ordering

RFC-0027's migration section reserves `0.12.0 → 0.13.0` for the `profiles` addition. That version
is gone: commit 8b49753, three hours after the RFC landed, consumed 0.13.0 for the handshake
corpus block, and cli/v0.9.0 released it. Live `tools.json` reads contract 0.13.0 with no
`profiles` key. Three writers to one frozen contract — banner shipped, profile pending, write tier
pending — and no recorded ordering is how the collision happened.

**Decision, in two parts.** First, the rule that prevents the recurrence: **a contract version is
claimed at landing, never reserved in prose.** An RFC's migration section names the *kind* of bump
(minor, additive) and takes its number from wherever `tools.json` stands on the day it merges.
Second, the expected ordering onto the next free versions: **RFC-0027's `profiles` change lands
first, at 0.14.0; this RFC's `act` tier lands second, at 0.15.0.** The profiles change is further
along — RFC-0027 is written and gated only on the one question that needs a live connector (#428)
— while this RFC's build follows its acceptance and #460's build track. Both are additive minors.
If the landing order inverts, the numbers swap under the claim-at-landing rule and nothing else
changes; what is binding is that they are **two separate minors, never one** — two contract
changes sharing a version is two changes sharing a rollback.

RFC-0027 receives a dated coordination note to this effect (§7).

### 2.6 The corpus snapshot across a write *(decided 2026-09-18, built 2026-09-21)*

**The question §2 did not ask.** `ServerState` is a startup snapshot and contract 0.9.1 says so
in as many words — *"every read comes from the corpus built on disk when the server started, and
that freshness is a restart"* — and the connect-time banner reports the same fact. `graph`,
`graph_across`, `nodes`, `classes`, `citations` and four more fields are loaded once. So a tier
that writes raises a question about every read beside it, and §2 decided placement, identity and
membership without touching it.

**Decision: a write invalidates the snapshot and the server reloads it.** One corpus answers
throughout a connection. The two declined options were *act tools read the working tree per call
while the read tier keeps its snapshot* — honest, and it puts two corpora on one connection,
which is precisely what `graph_across` exists to prevent elsewhere in that file — and *document
that a re-read needs a restart*, which is cheapest and leaves #474's own loop open.

This is a **contract-visible change** and is carried as one rather than absorbed: `tools.json`
takes it at 0.22.0, `docs/mcp-server.md`'s snapshot paragraph is amended, the connect-time banner
says so on an `act`-declaring server, and this section is the dated record the decision asked
for.

#### What building it found, which the decision was premised on and which does not hold

The premise was that *after an `act` call writes a `propose/*` branch, every read tool on that
connection keeps answering from the pre-write corpus* — so a proposing agent reading back would
see stale state. The first half is true and **the consequence does not follow**, for a reason
`cmd/propose/write.rs` states about itself: the commits are built against a **temporary index**
and the ref is created with `update-ref`, so *"a run changes nothing a person can see and is safe
mid-edit."* The working tree is untouched, HEAD does not move, and everything `ServerState::load`
reads — the corpus walk, the class files, the query graph, the index metadata,
`provenance.commit` — is byte-identical before and after.

**So the reload is a correct no-op for the only write this tier has, and no response observably
differs.** That is stated in the contract, the documentation and the upgrade note rather than
left for a client to discover, because a client that reads "the snapshot may move" and drops a
correct assumption has paid for a change nobody can see.

It is implemented anyway, and the case for it does not rest on the premise that failed:

- it costs one corpus re-walk on a call that has already written to git;
- the first act tool that *does* touch the working tree is then not also a contract change,
  which is the thing this RFC exists to avoid doing twice;
- a test pins the property in the direction that can go wrong. `a_write_changes_nothing_a_read_
  tool_answers_today` asserts five read tools answer identically across a `propose`. If that ever
  goes red, the amendment has started meaning something, and the signal arrives at the change
  that made it mean something rather than in a client's bug report.

**Reversing this at review** means taking option (c) — the promise stands unchanged, the reload
comes out, and #474's DoD is met by the receipt the call returns rather than by a re-read. Given
what the build found, that is now a smaller change than it looked in September: nothing
observable would move either way. What it would cost is the third bullet.

#### One consequence for the implementation

`ServerState::load(root)` took a root and stored it nowhere, while `propose` resolved its own
from the working directory via `repo_root()` — so the two disagreed on any server started outside
its corpus, which `serve --root` (#421) exists precisely to allow. Carrying the root on
`ServerState` was needed under every option; under this one it is load-bearing, because the
reload has to know what to reload. `cmd::propose::run(root, opts)` is the entry point that makes
the server's root the one that governs.

#### The contract version, under §2.5's own rule

§2.5 expected `profiles` at 0.14.0 and this tier at 0.15.0. Both numbers are gone: `profiles`
never landed, and live `tools.json` passed through 0.15.0–0.21.0 on other changes. That is
§2.5's rule working rather than failing — **a contract version is claimed at landing, never
reserved in prose** — and what the rule gives on the day this lands is **0.22.0**. Three copies
move together: `mcp/tools.json`, `mcp/VERSION`, and the capability example in `mcp/README.md`.

**This number has now moved three times while one change was in flight, and each move is the rule
earning its keep rather than a mistake corrected.** The owner's 2026-09-18 answer said 0.20.0,
derived by applying the same rule to the `tools.json` of that day; the build claimed 0.21.0
because `tools.json` had moved to 0.20.0 under [RFC-0033](0033-remote-vector-index.md)'s remote
index (`f78633e`); and the edge-claim work took 0.21.0 while this pull request was open, so the
rebase claims **0.22.0**. In every case the rule governed and the
number was evidence for it — the same shape as §2.2's transport proxy, one section over.

What the rule is protecting against is visible in the third move and nowhere else: the rebase
**auto-merged cleanly onto a `tools.json` already at 0.21.0**, leaving two independent contract
changes sharing one version and no conflict marker to say so. §2.5's binding clause is that they
are *"two separate minors, never one — two contract changes sharing a version is two changes
sharing a rollback"*, and a reserved number would have produced exactly that silently. The
claim-at-landing rule is what makes the collision a thing somebody has to look for; **nothing
mechanical catches it today**, and a guard comparing the version against the previous release's
would be worth more than this paragraph.

## 3 — What the run invariant contributes

The reason a write tier is arguable *now*, when RFC-0020 declined it, is RFC-0026:

> A run authors **operational** commits directly. Every **epistemic** commit it produces goes to a
> proposal branch, and nothing merges itself.

— and the invariant is mechanically testable: classify every commit a run wrote by leading verb
and assert the epistemic ones are all on a `propose/*` ref, with `classify_commit` a parity
function fixtured in three SDKs. #474's DoD already demands this held over MCP exactly as over the
CLI. So the property RFC-0020's decline protected — a person reading the branch — is no longer
enforced by keeping the transport a shell; it is enforced below the transport, on the commits
themselves, whoever triggered them. §7 records this as an amendment to RFC-0020, not an override.

## 4 — What this does not touch

- **No code.** This RFC is the argument #474 said must happen before code. The build — the `act`
  tier in `tools.json`, the CLI dispatch, the conformance cases, the end-to-end streamflow
  demonstration, the over-MCP invariant test — lands under this RFC once it is accepted, as
  #474's build half, in #460's build order.
- **No `tools.json` change in this PR.** The canonical list changes on the record when the build
  lands (§2.5 for the version it takes). A frozen contract that quietly grew is worse than one
  that changed on the record — and one that changed in the argument's PR is the same defect from
  the other side.
- **The remote author's shape.** Registry row or verified subject claim, and what committer
  identity a wire request yields — #427's question, opened when Phase 3 is taken up (§2.2).
- **The thirteen read tools, the profiles mechanism, the node model, synthesis.** Unchanged.
  `cmd/sangha.rs` stays read-only and Article V is not in play: an `act` tool runs strictly below
  resolution, exactly as `propose` does.

## 5 — Migration & compatibility

When the build lands (not now):

- **Parity layer.** `mcp/tools.json` gains the `act` tier and capability; contract takes the next
  free minor at landing (expected 0.15.0, after `profiles` at 0.14.0 — §2.5). New conformance
  cases: an `act`-declaring server passes the act cases; a non-declaring server refuses in the
  frozen shape and has them skipped; capability flag and tool list checked for agreement — all of
  it the existing harness, pointed at one more tier.
- **Rust CLI.** stdio `serve --mcp` may declare `act` behind explicit configuration; the HTTP
  server refuses to declare it until #427's author exists (a startup error, not a silent
  downgrade).
- **TS and Python servers, derived repositories.** Unaffected until they opt in. A server that
  declares nothing serves the thirteen read tools it serves today; the change is additive for
  every existing consumer.

## 6 — Alternatives considered

- **A separate opt-in tier mechanism.** Argued in §2.1 and declined: its real content survives as
  the opt-in declaration rule; its structural cost (second list, second refusal token, second
  agreement check) does not.
- **Gate the write tier on transport instead of identity** — stdio may write, HTTP may not, full
  stop. Simpler, and wrong twice: it hard-codes today's accident (stdio implies a local person)
  into the contract, and it forecloses #429 permanently instead of gating it on #427. The identity
  gate subsumes it: today the two rules license identical surfaces; they diverge exactly when #427
  lands, which is the point.
- **Wait for #427 before deciding anything.** That parks stdio-local writes — `due` discharged by
  the agent that read it, #576's whole epic — on an OAuth question they do not have. D3 parked
  #427 on its own merits; inheriting that park here would let the deferred question gate the
  undeferred one.
- **Decide it in RFC-0026 as an amendment.** RFC-0026 declares no MCP contract change and its
  scope is what a run may author, not what a server may serve; the RFC-0017/0018 precedent is one
  RFC per contract change. RFC-0026 gets the dated answered-here note instead (§7).

## 7 — The amendment set

Landed with this RFC, as dated blocks in the named files, so the record changes where it stands
rather than by supersession at a distance:

- **RFC-0005** — a dated pointer block: `tools.json` is the canonical list; the contract grew on
  the record through RFC-0017, RFC-0018, RFC-0019 and the issue-level bumps the parity README
  documents; RFC-0027 (profiles) and this RFC (the `act` tier) extend it next.
- **RFC-0020** — its decline of an MCP `propose` tool is **amended, not overridden**: the decline
  reasoned from *"a tool proposing to a tool, and the whole design turns on a person reading the
  branch"*, and the person reading the branch is preserved — RFC-0026's invariant enforces it on
  the commits rather than at the transport, and §2.2's gate ensures the tool call has an author.
  What lapses is only the inference that the transport must therefore stay shell-only.
- **RFC-0026** — open question 2 is answered here; a dated note says so and points at this RFC,
  including the discharge of its #426 clause (§2.4).
- **RFC-0027** — a dated version-coordination note: 0.13.0 was consumed by 8b49753 and released
  in cli/v0.9.0; `profiles` takes the next free minor at landing (expected 0.14.0), under §2.5's
  claim-at-landing rule.

#474's DoD correction ("lands in RFC-0025" → lands here) and the #427/#429 composition
cross-references are tracker comments, posted when this RFC is accepted for review — they change
issue text, which this repository amends by comment, not by RFC.

## Open questions

- **The tier's name.** `act` is recommended because §2.3 puts a read-only report in it — a tier
  named `write` holding a tool that only reads would misdescribe itself. `run` collides with the
  orchestrator's noun. Reversible at review with no downstream cost until the build lands.
- ~~**One `act` tier or two?**~~ **Answered 2026-11-05 (#1444, #1452): one.** The question
  was raised again when the scaffold turned `act` on by default. A second tier would have let a
  default serve `propose` while withholding `run`. The owner chose `"when-identity"` instead,
  which serves or withholds the single tier whole. A future surface that wants *plan* separated
  from *perform* can still split it additively, as a minor under §2.5's rule.
- ~~**What explicit configuration declares `act`?**~~ **Decided at the build, 2026-09-21: a
  `[serve] act = true` key in the corpus's own `.yidam/config.toml`.** The third option offered
  here, `.yidam/capabilities.toml`, **does not exist** — the name appears in RFC-0026 and
  RFC-0028 prose and nothing reads it — so the choice was a key or a flag. A flag puts the
  declaration in the argv of whatever launcher spawned the process, which makes *may a tool write
  into this corpus* a property of who started the server rather than of the corpus that has to
  live with what got written. §2.1's rule is that the declaration is *configuration*, and a
  repository's own committed file is what expresses that.
- ~~**How a draft reaches the lander**~~ **Answered 2026-12-23 (#429): a scheduled run sweeps
  them.** §2.2 says where a draft waits. As opened 2026-12-04, two shapes were open. The
  server submits a one-node landing, under an account that may create a `Workflow` and nothing
  else, as the Sensor's account does in [Cluster runs](../cluster-runs.md). Or a scheduled run
  sweeps the drafts that are pending. The first lands sooner and gives a pod the network can
  reach one more permission.
- ~~**What `propose` answers before the landing**~~ *(opened 2026-12-04, #429; answered 2026-12-23:
  a new field, under **The server that drafts** in §2.2)*. On loopback the
  answer names a branch that exists. Off loopback it would name a draft that has not landed and
  may yet lose the race. Either the result says so in a new field, which is a contract minor
  under §2.5's rule, or the call waits for the landing. Neither needs a new tool.
