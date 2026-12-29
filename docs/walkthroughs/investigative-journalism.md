# Investigative journalism walkthrough

*A newsroom can hold every document a story rests on and still not be able to say, before
publication, which findings would collapse if one source turned out to be wrong.*

The corpus is [`examples/journalism/`](../../examples/journalism/README.md) — twelve instances
across four classes, and a two-vault configuration. Every transcript here is output from a run
against it.

[Browse this corpus as a page](https://goedelsoup.github.io/yidam/main/corpora/journalism/), with nothing installed.

**Nothing in it is real.** Ostreza Freight Holdings, its officers, the regulator and every
finding are invented. That line is drawn harder in this domain than anywhere else in yidam's
examples, and [the corpus README says why](../../examples/journalism/README.md#nothing-here-is-real-and-in-this-domain-that-line-is-drawn-hard).

<details>
<summary>Runnable example · Set up journalism locally</summary>

[Install the CLI](../installation.md). Start in a new, empty directory outside your projects. Use a shell with Git identity configured.

```sh
git init -q -b main journalism && cd journalism
yidam init --example journalism
(cd .. && git init -q -b main property && cd property && yidam init --example property)
```

The last command creates the property repository used by the cross-repository queries. Run the walkthrough commands from `journalism`.

</details>

## The work, before a corpus

Two questions have to be answered before a story runs, and neither is answered by the folder
the material is in.

**What does each finding rest on?** Not "do we have documents" — every finding has documents.
Which ones, how many, and whether they are independent. A finding supported by two documents
from the same office is closer to a finding with one document than to a finding with two.

**What may leave the building?** Some material is public. Some was provided on terms
permitting reporting and not republication. The distinction lives in somebody's memory of a
conversation, and it has to survive the person who had it, the departure of the reporter, and
an automated pipeline that packages an archive.

The usual answer to both is a spreadsheet, maintained alongside the work and consulted at the
end. It goes stale in the direction that matters: a new document is added to the folder and
the row is written later, or not at all.

## The ontology dialogue

**What are the irreducible kinds?** An `entity` — a company, agency or person. A `document` —
one document and the terms it arrived under. A `finding` — something the reporting asserts.
A `thread` — a line of inquiry, which outlives any particular finding.

**What relates them?** A finding is `supported-by` documents and is `about` an entity. A
document is `obtained-from` an entity. A thread `pursues` findings.

**One entity class, for sources and subjects both.** `entity/state-transport-board` is both at
once — the board's own conduct is a live question here *and* a third of the documentary record
came from it. Two classes would have put the interesting node in neither.

**The class that was rejected: `allegation`.**

It is the natural shape. A newsroom knows things it cannot print, and they feel like a
different kind of object from a finding.
[`decisions/allegation-is-not-a-class`](../../examples/journalism/.yidam/decisions/allegation-is-not-a-class.yml)
refuses it:

> An allegation class is a place to put assertions with no provenance, and having such a place
> is the failure this corpus exists to prevent. The nodes in it would be exactly the ones most
> in need of the discipline the rest of the graph is under — and they would be outside it, in a
> class whose whole definition is that the usual requirements do not apply.

So an allegation with a document is a finding; one without is a finding at `[open]` whose
`supported-by` list is empty. The cost is that `[open]` now covers two distinguishable states,
and the count of `supported-by` edges is what distinguishes them — which is the traversal the
whole corpus is arranged around.

## The corpus

```console
$ yidam graph-check
Checked 12 instances across 4 classes — all clean.

$ yidam lint
lint: 0 finding(s), no errors
```

## Claims, honestly tagged

The tiers map onto newsroom standards without translation. `[verified]` means two independent
documents support it. `[inference]` means it follows from verified facts and nobody said it.
`[open]` is what is still being chased.

`finding/officer-tenure-overlap` is the one worth reading, because it is the tier that gets
promoted by accident:

> It follows from two verified facts — the governance section gives the tenure, the inspection
> file gives the order's period — and no document says it. That is exactly what the inference
> tier is for, and promoting it because both inputs are verified is the most common way a
> corpus like this degrades: **an inference from verified facts is still an inference.**

And the second decision record is about a conflation that would move a tag for the wrong
reason:
[`hosting-and-standing-are-separate`](../../examples/journalism/.yidam/decisions/hosting-and-standing-are-separate.yml).
Whether a document may be republished says nothing about how well it supports a finding. A
finding may stand at the verified tier and rest entirely on material this corpus may never
publish; that is the ordinary condition of the work.

## The catalog, and what it does not answer

Three sources. Each entry carries an artifact record with a digest and a `redistributable`
flag, and each says what it cannot answer.

**A filing is the registrant's account of itself.** It is a primary source for what the
company said and a weak one for what happened. An absence in Item 3 is evidence of what was
disclosed, not of what exists — which is why `finding/undisclosed-consent-order` needs the
inspection file too and would be unsupportable on the filing alone.

**A withholding is not an absence.** The records response was released *in part*, citing
5 U.S.C. § 552(b)(4) for confidential commercial information and § 552(b)(6) for personal
privacy. A (b)(4) citation says the agency **has** the record and treated something in it as
confidential — a fact about the record that survives its contents being unavailable, and a
location that can be appealed. That is why `finding/deferred-maintenance` is `[open]` rather
than unsupported: there is a known place where the answer probably is.

**Terms are not a licence you can look up.** `catalog/confidential-material` records material
provided on terms permitting reporting and not republication. They were agreed with a person
and are recorded in prose. A `redistributable: false` record is the machine-actionable
half; the paragraph in the entry is the half a person has to read.

## The question a folder cannot answer

Ask which findings rest on one document. The question is about every finding at once, so it
is asked of the class, not of a finding found by its words:

```console
$ yidam query 'finding[#supported-by=1]' --select label
1 result(s)
  Maintenance was deferred at two terminals  ()
1 step(s), 0 edge(s) walked, 4 of 12 node(s) read, ~13 token(s)
```

`#supported-by` counts the distinct documents a finding rests on. One finding has exactly one.
Two others rest on two or more. The fourth rests on none: it is the `[open]` finding about who
owns the terminal site, and `#supported-by=0` is the query that names it.

Then ask where that one document came from:

```console
$ yidam query 'finding[#supported-by=1] -supported-by-> document -obtained-from-> entity' --select label
1 result(s)
  Ostreza Freight Holdings  ()
3 step(s), 2 edge(s) walked, 6 of 12 node(s) read, ~9 token(s)
```

**One document, and it came from the subject of the finding.** That is the pre-publication
conversation, and it is two facts rather than one. The first is a finding with a single source,
and the count answers it for the whole corpus in one query. The second is that the source is
the party the finding is about. The query names the entity; seeing that it is the finding's own
subject still takes a reader, because no query joins `obtained-from` to `about`.

Neither fact is visible in a folder. The second is not visible even in a list of documents,
unless somebody remembers where each one came from.

The count is the real one, not the page: `--limit` bounds the projection and never the
traversal.

## What may leave the building

The corpus declares two stores, because a newsroom's derived output and the documents its
reporting rests on have different readerships. The public one is an `s3://` url that names no
real bucket. The one for source documents is `file:vault`, a directory of the repository, so a
copy of the corpus arrives with its store. It holds the invented filing and the invented
response letter. The memo is not in this repository at all: its catalog entry records the terms
and no digest.

A fetched artifact lands in a cache on this machine. Point the cache somewhere you can delete:

<!-- transcript-setup -->
```sh
export YIDAM_CACHE_DIR=.vault-cache
```

Then ask the repository what it declares:

```console
$ yidam vault list
default
  url       s3://ostreza-newsroom-public/yidam
  audience  Anyone who can read this corpus. Derived output only — index, embeddings, bundles.
  holds     index, embeddings, bundle
  routed    0 artifacts the corpus names
  store     unusable — no credentials for vault `default`.
            Set YIDAM_VAULT_DEFAULT_ACCESS_KEY_ID and YIDAM_VAULT_DEFAULT_SECRET_ACCESS_KEY, or YIDAM_VAULT_DEFAULT_ROLE_ARN and YIDAM_VAULT_DEFAULT_WEB_IDENTITY_TOKEN_FILE; or AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY, or AWS_ROLE_ARN and AWS_WEB_IDENTITY_TOKEN_FILE.
            Credentials come from the environment only — `.yidam/config.toml` is committed and must never carry one.

sources
  url       file:///tmp/journalism/vault
  audience  Anyone with a copy of this repository. Source documents that may be redistributed.
  holds     catalog
  routed    2 artifacts the corpus names
  store     ready

  cache     .vault-cache
```

`audience` is required and nothing can check it. It is not a security control; it is a
statement of intent that lives in the repository and outlasts the person who made it. Here it
says that whoever has a copy of the repository can read what `sources` holds, which is why only
redistributable documents are in it.

`store` is the part that *is* checkable, and it is checked before anything is sent rather than
at the moment of sending. A directory needs no credential. `default` has none configured, so it
reports what it would need.

### Fetching what the story rests on

The clone has the catalog, which names two artifacts by digest, and an empty cache:

```console
$ yidam vault pull
fetched b17f29831bbd464250b3ec64d22988bdd5f81461e653f09bb9ab9f6e96981d19 from `sources` (.yidam/catalog/edgar-filings.md)
fetched 6f948622ce12cf73102fb2481e6aaf0f73471a06f613ad724ec212f7049a3821 from `sources` (.yidam/catalog/transport-board-records.md)

2 artifacts named by the corpus; 2 fetched; 0 already cached; 0 unavailable
```

Both arrive, each checked against its digest before it is filed. A digest no store held would
be reported by name, and the command would exit 1, so a script cannot mistake one document
for two.

A digest is no name to open a file by. `materialize` gives each cached artifact its catalog
entry's name:

```console
$ yidam vault materialize
.yidam/vault/edgar-filings/edgar-filings.txt
.yidam/vault/transport-board-records/transport-board-records.txt

2 materialized; 0 not cached (`yidam vault pull` fetches them)
```

It refuses to write unless git ignores the destination, which is why the corpus ships a
`.gitignore` naming `.yidam/vault/`.

### What a push refuses

The memo may be reported and may not be republished. Record that where a command can act on
it. The newsroom's copy is not here, so this files a stand-in, then adds its digest to the
memo's entry in your copy of the corpus:

<!-- transcript-setup -->
```sh
# Invented bytes, standing in for the document.
memo=$(mktemp)
printf 'Invented example text. A stand-in for a memo, not a real one.\n' > "$memo"
digest=$(yidam vault put "$memo")

# The record goes at the end of the entry's frontmatter.
entry=.yidam/catalog/confidential-material.md
awk -v d="$digest" '/^---$/ && ++n == 2 { print "artifacts:\n  - sha256: " d "\n    redistributable: false" } { print }' \
  "$entry" > entry.tmp && mv entry.tmp "$entry"
```

```console
$ yidam vault push
sources — Anyone with a copy of this repository. Source documents that may be redistributed.
  → file:///tmp/journalism/vault

3 artifacts named by the corpus; 0 sent; 2 already stored; 0 not cached; 1 refused

Refused:
  sources — Anyone with a copy of this repository. Source documents that may be redistributed.
    cb10bd28e7f5e5fc0495ba40d49f57416cedc3b4d3d1937e45314234823ff65e — .yidam/catalog/confidential-material.md records `redistributable: false` — licensed to read, not to host
```

The two redistributable documents are already in the store. **The memo is refused, by name,
under the audience of the store it was headed for**, so the reader learns what they were about
to publish to as well as what stopped. The bytes are in the cache and nothing sends them.

Nothing about that refusal depends on anybody remembering the terms at the moment of the push.
The terms were recorded when the document arrived, in a committed file, and the refusal is a
consequence of the record rather than of anybody's attention.

## The research this newsroom does not own

Who owns the land the terminals sit on is a title question, and the newsroom has not traced it.
The title research exists — it is the [property corpus](property-research.md), produced by a
different team against a different ontology — and this corpus **reads it without owning it**:

```toml
# examples/journalism/.yidam/tonpa.toml
[dependencies.property]
path = "../property"
```

A path dependency rather than a fetched bundle, which is what
[sharing a derivation](../sharing-derivations.md) documents for exactly this case. Nothing is
fetched, hashed or locked, because hashing a working tree that changes under you records
nothing:

```console
$ yidam tonpa status
  [linked]         property  → ../property  (path, unpinned)
All 1 package(s) up to date.
```

### The question, asked twice

Before publication, ask what is still unresolved in the material the story rests on. Locally:

```console
$ yidam query '*[claim_tag=open]' --select label
4 result(s)
  Maintenance was deferred at two terminals  ()
  Who owns the terminal site is not established here  ()
  What the regulator found, and what the filing said  ()
  Conditions at the terminals  ()
1 step(s), 0 edge(s) walked, 12 of 12 node(s) read, ~55 token(s)
```

And across what it depends on:

```console
$ yidam query --across '*[claim_tag=open]' --select label
5 result(s)
  Maintenance was deferred at two terminals  ()
  Who owns the terminal site is not established here  ()
  What the regulator found, and what the filing said  ()
  Conditions at the terminals  ()
  [property] 1961 conveyance — indexed, not located  ()
1 step(s), 0 edge(s) walked, 24 of 24 node(s) read, ~68 token(s) — across the dependency set
```

**Read those two lists together.** The newsroom's own open question is *who owns the terminal
site*. The title research that would answer it has an unresolved gap of its own, at 1961, and
the chain stops there. A reporter who assumed the title work was settled would have been
building on a chain with a known break in it — and the break is in a corpus nobody here wrote.

Every foreign row says whose corpus it came from. The local query returns none of them: the
boundary is not a rendering choice.

### What a cross-corpus citation is not

The [epistemic status section](../sharing-derivations.md) states the rule, and it is a claim
about the model rather than a note about the mechanism:

> - A foreign node may be **read** and **retrieved**. It is evidence an agent can consult.
> - A foreign node may **not** be an edge target. A local claim cannot rest on it structurally.

So `finding/terminal-site-ownership` has **no `supported-by` edges at all**, and stays `[open]`.
That is not a gap in the corpus; it is the boundary being honoured. The newsroom cannot make a
local claim structurally depend on research it does not own, cannot revise, and cannot stand
behind — and a claim that did would break silently the day the far side moved.

What closes that finding is a person reading the title research and writing down, *here*, what
it establishes. The dependency makes the reading cheap. It does not make the writing optional.

Reports stay local, which is the same property from the other direction:

```console
$ yidam graph-check
Checked 12 instances across 4 classes — all clean.
```

Twelve, not twenty-four. A `graph-check` or `lint` that silently counted another repository's
nodes would make every corpus metric in every derived repository meaningless.

## What this example does not show

**It does not model a source who is a person.** A confidential human source is the thing a
newsroom protects hardest, and the correct handling is almost certainly that they are not in
the corpus at all. Working out what *is* safe to record — a reference that means something to
two people and nothing to anybody else — is a real design problem this example does not
attempt.

**It does not do redaction.** `vault push` refuses a whole artifact. A document that is
publishable with three paragraphs removed is a common case and has no representation here;
the redacted version would be a second artifact with its own digest and its own record.

**It does not show the legal review.** Pre-publication review asks questions this corpus can
inform and not answer — whether a finding is defensible, whether an inference is fair comment.
The traversal tells you what rests on one source; it does not tell you whether to run it.

**Its findings are invented, and the company does not exist.** See the corpus README.
