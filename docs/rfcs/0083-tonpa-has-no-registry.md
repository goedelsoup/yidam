# RFC-0083 — tonpa has no registry: a dependency is declared by its address and held by its hash

- **Status:** Draft
- **Track:** I66
- **Relates to:**
  - #2326 (a cluster run skips an intersection over a path dependency). It is the case that raised
    the question, and §1.3 measures it.
  - RFC-0079, the amendment of 2026-12-06 ("landing from a cluster run"), which leaves a pinned
    path dependency on a cluster undecided. This RFC says what that decision is not, and §2.4
    says what it must keep.
  - RFC-0023 (remote vaults): the store a pod already reaches, the rejection of a mutable pointer
    outside git, `.yidam/publishable`, and the way a dependency's cost is counted.
  - RFC-0056 §2.4 and §4.4, which decline to publish the calculator kit through a registry. This
    RFC gives the same answer for corpora, for the same reason.
  - RFC-0019 (external citation): what a pin is for, and the measurement that found no consumer.
  - RFC-0063 (tonpa pins an export): the one consumer that has been measured.
  - RFC-0026, open question 1: publishing a bundle is the whole of the consent to be read.
  - #2327 (an untagged `github` dependency locks a moving URL). It is the one defect this
    investigation found in how a dependency is resolved, and it is fixed without a registry.
  - #204, #456 and #1466, the history of the fetched and the pinned sources.
- **Versioning layers touched:**
  - **tonpa, CLI, config, reports, MCP contract, SDKs, parity, prelude.** None. This RFC adds no
    command, flag, key, check or field.
  - **Docs.** When this is accepted, `docs/sharing-derivations.md` gains a section on hosting a
    bundle at a `url` (§2.3).
  - **The bump.** None.
- **Downstream reference case:**
  - city-engine declares six dependencies, each a sibling repository pinned to a commit. It is
    unchanged, and it is the evidence in §1.4. All six are of the kind §1.3 is about.
  - `examples/cloud-inventory`, whose `controls` binding is the skip #2326 reports.

## Summary

`yidam tonpa` keeps its three sources and gains no registry. A dependency is declared by where
its bytes are: a GitHub repository, a URL, or a path. It is held by what those bytes hash to, in a
lock file that is committed. Nothing in yidam turns a name into an address.

The question came from #2326. A cluster pod cannot install a dependency that lives in a sibling
checkout, and a registry is where other tools keep what a build machine fetches. Measured, the pod
is missing **bytes it can reach**, and it is not missing a name. It already knows the commit and
the digest it wants. A registry adds a host the pod cannot reach and a credential it does not
hold, and the dependency still has to be published before any index can point at it.

The store a pod can reach is the vault. It is addressed by hash, a pod already reads it before
it reads a URL, and a producer can already put a bundle there. What is missing is narrower than a
registry, and §1.3 lists it. The design belongs to the amendment #2326 asks for. This RFC settles
what that amendment is not, and what it keeps (§2.4).

For the rest: no consumer has a dependency that a lookup would have resolved, the one defect in
resolution is closed by a smaller change, and each registry shape puts a pointer outside git that
the committed lock exists to remove.

This RFC records the reasons, names the measurement that would change the answer (§5), and
records the form a lookup takes if it does (§4.2).

## Problem

### 1.1 What tonpa resolves

A dependency names exactly one source.

| Declared in `tonpa.toml` | Read from | Locked as |
|---|---|---|
| `github = "org/repo"`, with or without `tag` | `bundle.yiz` on that repository's release | the URL fetched, and the archive's `sha256` |
| `url = "https://…"` | that URL | the same |
| `path = "../sibling"` | the sibling's working tree | nothing; it is live |
| `path` with `rev = "<sha>"` | the sibling's git objects at that commit | the commit, and a digest of the corpus files |

One function turns a declaration into a URL: `resolve_url` in `cmd/tonpa/config.rs`. `add`,
`install` and `update` each call it. There is no lookup by name, no version range, no resolver
across dependencies, and no command that publishes. `yidam tonpa add hydrology` is refused: a
source with no scheme, no slash and no leading dot is not one of the three.

A producer publishes by tagging. `sadhana/github/workflows/release.yml` checks
`.yidam/publishable`, runs the privacy guard and `graph-check`, and attaches `bundle.yiz` to the
release ([Sharing a derivation](../sharing-derivations.md#publish-a-bundle)).

### 1.2 What the lock holds, and what `verify` proves

A fetched entry in `.yidam/tonpa/tonpa.lock` holds `name`, `url`, `sha256`, and four things the
bundle's own manifest reported: `commit`, `genesis`, `nodes`, and the embedding model.

`yidam tonpa verify` proves one thing. The copy on disk is the archive the lock names, and the
unpacked tree is what that archive holds (#2294). `install` fetches at the locked hash and refuses
anything else.

So the lock pins **bytes**. It does not pin an address, and it says nothing about who published
the bytes, whether the producer has withdrawn them, or whether a newer bundle exists. A reader of
the lock who wants to check a dependency fetches `url`, hashes the answer, and compares. No other
party is asked.

### 1.3 The case that raised the question

#2326. A cluster run lands an intersection's record from a pod (RFC-0079, the amendment of
2026-12-06). The pod installs each dependency seat first. It can do that for a fetched bundle and
for nothing else, so `cluster workflow` leaves out a binding over a path dependency and names it
in the workflow's header.

A pod holds three things. The host corpus at the pin, with `tonpa.toml` and `tonpa.lock` in it.
The vault, and the credential to read and write it. And, when the binding has a dependency seat,
the internet apart from the remote. It holds no checkout of a sibling repository.

| Lock entry | What the pod does | Outcome |
|---|---|---|
| fetched | asks the vault for the lock's `sha256`; fetches `url` when the vault has none; checks the hash; puts the bytes in the vault | installs |
| pinned `path` | reads `../sibling` and a commit, and has no repository to read them from | not a step |
| live `path` | nothing; there is no entry | not a step, and `--land` refuses it from a checkout too |

**The pod is missing bytes, and it is not missing a name.** A pinned entry already says which
commit and what the corpus files digest to. The pod knows what it wants and has nowhere to read it
from. A registry turns a name into an address, and here there is no address to turn it into: the
sibling has published nothing. Once it publishes a bundle anywhere a pod can reach, the consumer
declares that address, the lock holds its hash, and the pod installs it as it does today. No
lookup takes part.

**The store a pod can reach exists.** Measured on 2026-12-06 with two scratch corpora and a
`file://` vault.

1. A producer runs `yidam vault push --bundle`. Its `.yidam/bundle.yiz` goes into the vault
   byte for byte, under its `sha256`, after the `.yidam/private-paths` guard, into a vault whose
   `audience` someone wrote down.
2. A consumer that adds the same bundle by URL locks the same `sha256`. The vault's key and the
   lock's hash are one value.
3. A pod asks the vault for that hash before it tries the URL. The suite's fixture declares its
   dependency at a URL that serves nothing, and the step installs.
4. `yidam tonpa install` in a checkout does not. With the URL dead and the vault holding the
   bytes, it exits 1 on the refused connection, while `yidam vault get <sha256>` returns them.

So the pieces are a producer that can store a bundle by hash, a lock that records the hash, and
a pod that reads by hash. Four things are missing, and none is a registry.

1. **A checkout's `install` never reads a vault.** A pod's does.
2. **`add` cannot name a bundle that is in a vault or on disk.** The first lock needs a URL that
   asks for no credential.
3. **Only a pod puts a dependency's bytes in the host's vault,** and only after it fetched them.
4. **A pinned path has no archive.** Its `sha256` is a digest of the corpus files, defined over
   content because two archivers write two byte streams. A vault cannot be asked for it.

`cluster pin` cannot close the fourth on its own. The pin pod clones the remote and nothing
else, so it has no sibling either. The sibling is in hand at one moment: when `add` or `update`
writes the lock, in a checkout.

### 1.4 The other pressures, measured

Five things a registry is usually built for. Each was looked for in the tracker, the RFCs, and
the corpora that exist. Measured 2026-12-06 at `f873a4f1`.

**The consumers.** Nineteen repositories carry a `.yidam/corpus/`. One of them has a
`.yidam/tonpa.toml`: city-engine, with six dependencies. All six are `path` with `rev`. None is
fetched. It declares no vault. RFC-0019 took the same count on 2026-09-20 and again two days
later, over seventeen and
then eighteen repositories, and found no `tonpa.toml` at all. This repository's own tree holds
six more, in three examples and three fixtures: five `path` and one `github`, and the `github` one
is a fixture that nothing fetches.

**The tracker.** 100 issues mention tonpa. None asks for a lookup by name, a way to find a
corpus, a version range, a way to withdraw a bundle, or a signature. Searches for `registry`,
`discover`, `yank`, `signature`, `provenance`, `semver` and `version range` return issues about
other things: the npm and mise registries this project delivers to, a yanked crate in
`Cargo.lock` (#1989), and the MCP server's missing `server.json` (#2279).

What the tracker does hold is the direction the one consumer moved. #1466 opens: *"It has no
remotes or releases, but it needs reproducible reads."* city-engine left hand-copied packs for a
sibling pinned to a commit. It moved toward git, and away from a hosted artifact.

| Pressure | Cases found | What they are |
|---|---|---|
| Finding a corpus | none | |
| `github` is tied to GitHub Releases | #204, #2327 | a missing producer workflow, since built; and a moving URL in the lock |
| No "latest compatible" | none | |
| No yank or deprecation | none | |
| Trust in a fetched bundle | none filed | the lock is trust on first fetch |

#2326 is on none of these rows. It is a sixth pressure, a build machine that cannot reach a
dependency, and §1.3 is its measurement.

**The coupling to GitHub is real, and it is not a lookup problem.** #2327 is the live case.
`tonpa add org/repo` locks `releases/latest/download/bundle.yiz`. After the producer's next
release, a fresh clone gets `hash mismatch` from `install`, and neither committed file names the
tag that still serves the locked bytes. Reproduced with two bundles of 12 and 13 nodes. The fix is
to resolve the tag when the dependency is added. GitHub answers the `latest` URL with a redirect
to the tagged one, so the fix needs no API call and no new dependency.

A corpus that cannot use GitHub Releases already has the `url` source. RFC-0023 says of the
release route that it is "public and therefore unavailable to a private corpus". What a private
corpus lacks is a credential on the fetch: `fetch_bytes` sends none. A registry would not supply
one. It would need one of its own.

**"Latest compatible" has no definition here.** A bundle's manifest carries `bundle_version`,
which versions the archive layout, and `commit`. Nothing versions the corpus. A range such as
`^1.2` promises that a minor release keeps what the consumer relied on. A corpus makes no such
promise, and yidam does not let a consumer rely on one: a foreign node may be read and may not be
an edge target, and a `cites:` entry pins the commit it read (RFC-0019). The compatible version of
a corpus is the one that was read.

**A yank would be a producer's edit to a consumer's build.** RFC-0019 keeps
`external-citation-pin-moved` at Warn because "a producer's release could turn a consumer's CI red
without the consumer changing anything", and calls that "the failure mode a pin exists to
prevent". A yank flag read at install is that failure, built on purpose. A producer who must
withdraw a bundle deletes the release. Every consumer's next fresh `install` then fails on a 404
that names the URL, and every installed copy keeps verifying.

**Provenance is a separate question.** A registry that signs nothing adds no provenance. It adds a
second party who can change what a name means. A signature needs no registry. §6 leaves it open.

### 1.5 What any shape is held to

1. **The lock and its hash stay the source of truth.** A build is reproducible from the two
   committed files and the bytes they name.
2. **Nothing outside git answers a question git already answers.** RFC-0023 rejected a mutable
   `refs/index/latest` because the question then "has two answers that can disagree", and
   concluded: "A committed lock file costs one line and removes the question."
3. **Publishing is the consent.** A corpus is readable by others when its repository holds
   `.yidam/publishable` and its release passes the guard. RFC-0026 notes that this is "currently
   the whole of the consent", and leaves open whether that is enough past one organisation.
4. **The guard runs where the bundle is built.** `release.yml` re-reads `.yidam/private-paths`
   against what enters the archive, because "the artifact outlives the access".
5. **The `tonpa` feature buys the network and nothing else.** It is `reqwest` and `tokio`, in the
   default build. RFC-0023 counted each candidate dependency in resolved packages and took the one
   that added none.
6. **A fetch runs under two limits.** `YIDAM_FETCH_IDLE_SECS` and `YIDAM_FETCH_TOTAL_SECS` apply
   to each fetch on its own. An index is one more fetch before the first.
7. **`tonpa.toml` refuses a key it does not know** (#2246). A new key in a dependency table stops
   every command that reads the file, in every CLI from #2246 up to the release that adds the key.
   A CLI from before #2246 drops the key without a word.
8. **yidam operates nothing.** Every channel it ships through is a static artifact on a host
   someone else runs: GitHub Releases, npm, a Homebrew tap, a docs site. CI is hermetic, and no
   test reaches a service.
9. **A step reads a pin.** A cluster run is "a function of one commit". A step pod reaches the
   vault, and one with a dependency seat reaches the internet apart from the remote. Each host a
   pod must reach is an egress rule and a credential in a pod.

## Proposal

### 2.1 The rule

A dependency is declared by its address and held by its hash. tonpa resolves no name.

The three sources stay as they are. A fourth source is added only when it is an **address**: a
place bytes are read from, which the lock can record beside their hash. A name that some other
party maps to an address is not a source.

**A store keyed by hash is not a registry.** A vault answers one question: the bytes for this
hash. It has no names, so nobody owns one, and no entry can come to mean something else. The
lock already holds the key. A registry answers a different question, where a name is, and the
answer can change. The first is where a dependency may be kept. The second is what this RFC
declines.

### 2.2 How a reader of `tonpa.lock` verifies a dependency

Unchanged, and it is the property the rule protects.

| Source | The reader does | Who else is asked |
|---|---|---|
| `github`, `url` | fetch `url`, hash it, compare to `sha256` | nobody |
| the same, in a pod | take the bytes from the vault by `sha256`, or from `url`; hash, compare | nobody |
| pinned `path` | read the sibling at `rev`, digest the corpus files, compare | nobody |
| live `path` | nothing; it is not locked, and `status` says so | nobody |

The vault is asked for bytes and is not trusted for them. A pod hashes what it was given and
refuses anything the lock does not name, whichever place answered.

### 2.3 What closes each pressure instead

- **A pod that cannot reach a dependency.** #2326. The dependency's bytes are kept in the vault
  under a hash the lock records, and every installer asks the vault before it asks the address.
  That closes the four gaps of §1.3 and adds no host, no credential and no egress to a pod.

  #2326 lists three options. Two of them are this one. "The dependency bundled into the vault"
  and "requiring a fetched bundle" both end with a blob hash in the lock and the blob in the
  vault. They differ in who makes the archive: the consumer, from a sibling checkout, when the
  lock is written; or the producer, with `vault push --bundle`.

  The third option, a second remote the pod may read, costs what a registry costs a pod
  (constraint 9). It is a second credential in a step. It is egress to a git host, and a
  sibling usually lives on the remote's own host, the one place a step is kept from. And it is
  a run that depends on a remote nobody pinned. It also needs something to turn `../sibling`
  into a remote's URL. Under
  §2.1 that is a `git` address declared in `tonpa.toml`, and never a lookup.

  This RFC does not design the route. The amendment to RFC-0079 that #2326 asks for does, and
  §6 lists what it has to settle. Until then the answer is the one RFC-0079 gives: a host that
  wants cluster landing depends on a fetched bundle.
- **The moving URL.** #2327. `add` resolves `latest` to a tag and locks the tagged URL. This is
  the one change to resolution this investigation supports.
- **A host other than GitHub Releases.** The `url` source, documented.
  `docs/sharing-derivations.md` gains a section that says: put the tag in the path, never replace
  a file at an address a consumer may have locked, and run the release workflow's guard before the
  upload, since `workflow_dispatch` builds and guards without publishing.
- **Finding a corpus.** A list of bundles is a document. Whoever keeps one keeps it as a page of
  `tonpa add` lines. tonpa does not read it.
- **Withdrawing a bundle.** The producer deletes the release and says why in the next one.
  `tonpa update` already prints what a consumer cites that moved (#267).

### 2.4 What a later source must keep

If §5 fires, or a source or a store is proposed for another reason, it keeps five things. The
amendment #2326 asks for is the first that will be held to them.

1. `install` and `verify` read the lock and nothing else. A lookup is consulted by `add` and
   `update` only. A vault read by the lock's own hash is not a lookup.
2. The lock records the address the bytes came from, resolved, beside their hash. A reader
   verifies an entry without the lookup, and without the vault.
3. It resolves no new package into the default build. The vault's S3 client is in the default
   build already.
4. It is testable from a `file://` address, as RFC-0023's vault is, so no test reaches a host.
5. It gives a pod no host to reach beyond the vault and the address the lock names.

## What this does not touch

- **No command, flag, key or check.** `tonpa` keeps seven subcommands, and their help text stays
  as it reads. The MCP contract names a dependency "as `.yidam/tonpa.toml` names it", and that
  stays true.
- **Signing and provenance.** Not decided here (§6).
- **How a dependency's bytes reach the vault.** Not designed here (§2.3, §6).
- **The rest of #2326.** Whether a live path dependency ever lands from a cluster, whether
  `examples/cloud-inventory` stays the worked example of the skip, and how the skip is reported.
  None of the three turns on a registry.
- **A credential on a fetch.** Not decided here (§6).
- **Consent.** RFC-0026's open question stays open. This RFC adds no way to be read, so it adds
  nothing to consent to.
- **Path dependencies, pins and exports.** RFC-0063 stands as written.
- **Lists of corpora.** Nothing here stops a person or an organisation keeping one.

## Migration & compatibility

None. No file changes shape and no derived repository does anything.

## Alternatives considered

Each shape is held to §1.5. The fifth column is the question §2.2 answers for today's sources.
The last is what the shape gives the pod of §1.3.

| Shape | Costs | Gives up | Needs operating | A reader of the lock | The pod in #2326 |
|---|---|---|---|---|---|
| 4.1 Hosted registry | a service, accounts, a `publish` command, a token variable | constraints 2, 3, 4, 8 and 9 | yes, for as long as any lock names it | asks the registry where the bytes are | a third host, and a credential it does not hold |
| 4.2 Static index file | one key, one file format, one more fetch | nothing structural; it has no consumer | a file on a static host | verifies as today | nothing; no address exists for it to point at |
| 4.3 Git-hosted index | `git` beside every fetch, or a git library | constraint 5, or a light install | a repository and a merge policy | verifies as today | the same nothing |
| No registry | nothing | lookup by name | nothing | verifies as today | nothing on its own; the vault of §2.3 |

### 4.1 A hosted central registry, with `tonpa publish`

Rejected.

**It is a service.** Someone runs it, pays for it, answers for its uptime, and arbitrates who owns
a name. yidam runs nothing today (constraint 8), and a registry is not a thing that can be run for
a while. Every lock that names it depends on it for as long as that lock is installed.

**It moves the guard.** Today the privacy guard runs in the producer's own release workflow, on
the producer's own runner. A `publish` command would have to carry the guard into the CLI and run
it on a contributor's machine, against whatever that checkout holds.

**It widens the consent.** A release on the producer's repository is readable by whoever can read
that repository. An entry in a central registry is listed to everyone who can reach the registry.
RFC-0026 already doubts that publishing is enough consent past one organisation. A central
registry is that boundary, crossed by default.

**It answers a question twice.** The registry says where `hydrology 1.2.0` is, and the lock says
where the bytes came from. When they disagree, one of them is wrong, and RFC-0023 has already said
which to keep.

**It is the one shape that would hold bytes,** and so the one that offers #2326 anything. A
producer with no release host would have somewhere to publish. The vault is that place already.
It is one organisation's, it states its audience, it is keyed by the hash the lock holds, and a
pod carries its credential. A registry would be a second store with none of the four.

**RFC-0056 §4.4 has the short form:** "A registry dependency is outside the step's input state,
and the run could not say whether an answer still stands."

### 4.2 A static index file, named by `registry = "<url>"`

Not now. This is the shape to take up if §5 fires, so its form is recorded.

An index is one TOML file on any static host. It maps a name to a list of releases, each an
address and a `sha256`. A dependency names the index and a name. `add` and `update` fetch the
index, take the release asked for, and from there do what a `url` dependency does. The lock
records the resolved URL and hash, so `install` and `verify` never read the index, and a lock
entry outlives it. It adds no package: `reqwest` and `toml` are already in the build. It can be
self-hosted, and a `file://` index makes it testable.

What it costs is what any surface costs. One key in `tonpa.toml`, which every CLI from #2246 up to
that release refuses (constraint 7). One file format, versioned from its first day. A namespace,
owned by whoever keeps the file. One more fetch under the limits. A hash in the index that can
disagree with the bytes at the address, which needs a refusal and a message.

It is not built because nothing would use it. No repository has a fetched dependency, so no
repository has an address written twice. RFC-0019 names the pattern this would repeat: a surface
with no consumer.

### 4.3 A git-hosted index

Rejected in favour of 4.2, should either be needed.

An index kept as a repository gives its own history and review for free. It costs a way to read
git. tonpa already runs `git` for a pinned path, where a sibling checkout implies it. A fetched
dependency implies nothing of the kind, and the fetch is the half of tonpa that works in a
container with only the binary. A git library instead of the command adds dozens of packages to
the default build (constraint 5). An index file served over HTTPS from a repository's raw URL
keeps the history and is shape 4.2.

### 4.4 Version ranges in `tonpa.toml`

Rejected in §1.4. A range needs a statement of what a compatible release preserves, and a corpus
makes none.

### 4.5 A mise backend for bundles

Rejected in #397, for a reason that holds here: mise installs per machine and tonpa installs per
repository, beside the lock that pins it.

## Falsifier

This RFC is wrong when a registry would have resolved something that exists. Three measurements,
each zero on 2026-12-06:

1. **An address written twice.** Two repositories declare the same fetched dependency, and its
   host moves. Each consumer edits a URL by hand. Today no repository declares a fetched
   dependency.
2. **A name without an address.** An issue from someone who knew which corpus they wanted and
   could not find where its bundle is.
3. **A version nobody could choose.** A consumer with a fetched dependency who could not tell
   which release to pin, after #2327 has landed and `update` moves a tag.

One of these, with the repositories named, reopens §4.2. A count of corpora does not. Nineteen
corpora and one consumer is the evidence that corpora are written far more often than they are
read by another.

#2326 is not on the list. A pod that cannot reach bytes the lock already names is answered by a
store, and no lookup would have resolved it. It would join the list if the amendment found that
a pod needs to learn an address the lock does not hold.

## Open questions

1. **How a dependency's bytes reach the vault.** For the amendment to RFC-0079 that #2326 asks
   for. §1.3 found four gaps, and they come to three decisions.
   - **Does a checkout's `install` read the vault first, as a pod's does?** It is the smallest
     of the three, and it also lets a private corpus's bundle be installed with the credential
     the vault already carries, where `url` sends none.
   - **How is a bundle that is only in a vault first added?** `add` takes a URL, a repository or
     a path. A vault object has a hash and no URL. Under §2.1 a hash is an address.
   - **What does the lock hold for a pinned path?** The vault needs a blob hash, and the entry
     holds a content digest. A second, optional field is dropped by any older CLI that rewrites
     the lock, which is the hazard RFC-0063 records for `export`. The alternative is that a
     dependency a pod must install stops being a path dependency and becomes a fetched one, whose
     bundle the producer pushed.
2. **Is it still the same corpus?** The lock records `genesis`, a date. The manifest also carries
   `genesis_hash`, the one field that says which corpus a bundle is. An `update` that locked it
   could name the case where an address begins serving a different corpus. That is provenance
   without a registry or a key, and nobody has asked for it.
3. **A signature.** `release.yml` publishes `bundle.yiz.sha256` beside the bundle. No consumer
   reads it, and it proves nothing the lock does not, since one host serves both. A signature that
   means something needs a key the producer holds and a place the consumer learns it. Left open
   until a consumer fetches a bundle from someone they do not already trust.
