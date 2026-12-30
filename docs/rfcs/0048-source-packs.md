# RFC-0048 — A source is named by what it is, and fetched by something the corpus did not write (source packs)

- **Status:** Implemented
- **Commands:** `source check`, `source list`, `source search`, `source add`
- **Track:** I35
- **Relates to:**
  - RFC-0023 (the `artifacts:` record and `catalog-fetch`, which this extends rather than replaces, and whose `redistributable` default every pack inherits)
  - RFC-0026 (the invariant that a fetch writes bytes and never a node, restated here as the boundary a pack may not cross, and #460 decision 9, which this leaves standing)
  - RFC-0042 (the closed-prelude gluon arm, which this proposes as the only place a pack may carry logic)
  - RFC-0024 (the bar an embedded engine is measured against, which the gluon half of this proposal inherits rather than re-argues)
  - RFC-0045 (the precedent for measuring what derived repositories built for themselves and lifting the shape they agree on)
  - RFC-0005 (the MCP tool contract the two read-only tools of §8 are added to)
- **Versioning layers touched:** template (`guidelines/directories.md` gains the `identifier` location kind and the pack layout; the bootstrap skill's first-catalog-entry step offers packs) / tooling (one `source` command, an extended `catalog-fetch`, one migration, a vendored `yidam/sources/` tree) / bootstrap protocol (`prelude_sources` beside `prelude_domains`, pinned per pack) / **MCP contract (minor bump)**: two read-only tools, `search_sources` and `resolve_source` (§8). The catalog `type` set grows by four (§2.1).
- **Downstream reference case:** ten derived repositories on one machine — 1,069 catalog entries and every connector crate beside them — measured read-only on 2026-10-01.
- **Amended 2026-11-26 (#1366):** §5's archive lookup asks for the capture nearest the date the
  entry's bytes were retrieved, says so when it finds nothing to look up, and looks up `kind: url`
  locations under `--archive=url`. Decision 11.
- **Amended 2026-11-26 (#1589):** §5's archive lookup reads the capture it adds, records it as
  that location's artifact, and says whether its bytes equal the source's. Decision 12.
- **Amended 2026-11-26 (#1344):** §7's `socrata` drops CMS and gains `arcgis`, `census` reads
  `www2.census.gov` bulk files before `api.census.gov`, `caselaw` reads `static.case.law`, and five
  agencies wait for `us-federal` 0.2. Decision 13.
- **Amended 2026-11-26 (#1596):** §5's credentials name the host each is sent to, and a pack
  reaching more than one host must scope every one. Decision 14.
- **Amended 2026-11-26 (#1608):** §7's `us-federal` 0.2 reads EIA, IRS, NCES and NCEI files by
  path, and USGS waits. Decision 15.
- **Amended 2026-11-28 (#1682):** a pack may state its publisher's licence in `[licence]`, and
  §7 gains `legislation-uk`. Decision 16.
- **Amended 2026-12-26:** a pack that binds a host from the identifier names the host each
  credential is for, and the fetch refuses one that does not. Decision 17.
- **Amended 2026-12-26 (#2901):** the fetch refuses a request to a host no scoped credential
  names, unless the pack's addresses write out that host and every host a credential names. Decision 18.
- **Amended 2026-12-26 (#2837):** §5's `paginate` reads a service that pages by cursor, and an
  answer whose `Link` header names a next page is refused without it. Decision 19.

## Summary

A catalog entry is written by hand, and the only thing that can obtain the bytes it names is a
single plain `GET` (`cmd/catalog/transport.rs:47-101`). So derived repositories obtain their
sources somewhere else. Three of ten wrote working connectors, and they agree on five patterns
while sharing no code for any of them. Five more declared connector crates that are still READMEs.
One added about 330 scholarly entries one commit at a time, resolving each DOI against Crossref
and Europe PMC by hand. Of 1,014 entries with frontmatter, 220 record any `artifacts:`.

This RFC proposes a **source pack**: a directory the template ships, and a derived repository may
also write, that names a family of sources by identifier. It covers four things:

1. how an identifier **resolves** to a fetchable address.
2. how the publisher is to be **asked** for it (contact, key, spacing, archive).
3. what a new catalog entry for it **looks like** before anyone has read it.
4. optionally, a **pure transform** from what was fetched to a derived reading of it.

A pack performs no effects. The host does every fetch, through `catalog-fetch`, into `artifacts:`.
Logic a pack needs beyond a template is gluon under RFC-0042's closed prelude, so a pack cannot
reach the network, the filesystem or a node.

The aim is to make the connector the default instead of the exception: discovery and download
patterns a corpus inherits on day one, and a pack format a corpus can write for its own
publishers without writing a crate.

## Problem

### 1.1 What the catalog asks for, and what corpora wrote

| Measure (10 repositories) | Count |
|---|---:|
| catalog entries with frontmatter | 1,014 |
| entries recording `artifacts:` | 220 (4 repositories) |
| entries with a `url_template` location | 86 |
| entries with a Wayback location | 84 (6 repositories) |
| locations of kind `doi` or `pmc` — refused by `catalog-location-malformed` today | 30 |
| entries in a repository with no frontmatter at all | 46 |

The shape corpora reach for is an identifier, not a URL. A transport-engineering corpus wrote
`kind: doi, value: 10.1167/tvst.8.5.14` beside `kind: pmc, value: PMC6753881`, and the
location kind set (`parse.rs:163`) refuses both. The same corpus has 140 entries with an
identical signature: type `paper`, a `doi.org` URL, and a Europe PMC `fullTextXML` URL. Its
history shows 267 one-entry commits. That is a resolver, run by hand, 267 times.

Government sources carry identifiers just as clearly. They are written as URLs that embed them:

| Family | Entries / repos | Identifier inside the URL |
|---|---|---|
| State legislature (bill text, status) | 122 / 5 | general assembly + bill + version code |
| State revised code | 55 / 6 | section number |
| Courts (state supreme court, CourtListener, case.law) | 51 / 5 | citation, docket, reporter volume/page |
| Census (TIGER, gazetteer, API) | 54 / 4 | vintage + FIPS + table |
| Secretary of state (campaign finance) | 34 / 5 | report id |
| FEC | 18 / 3 | committee id, filing id |
| eCFR | 15 / 2 | date + title + section |
| govinfo / US Code | 15 / 3 | package id + granule |
| Socrata portals (CMS, CDC, HRSA) | 19 / 3 | dataset id + SoQL |
| BLS | 7 / 2 | series id |

The scholarly families — DOI/Crossref (179), Europe PMC/PMC (122) and arXiv (30) — appear in one
repository and are the largest by volume. The government families are smaller, and appear in
four to six repositories each.

### 1.2 What connectors corpora wrote, and the five things they each wrote again

Three repositories have connectors that make requests: a school-funding corpus (one `connect`
crate, 21 connectors, 207 declared sources, ~5.7k lines), a legislator dossier (six crates behind
a `live` cargo feature, ~22k lines with committed data), and a housing corpus (one REST client,
1.5k lines). Eighteen more connector crates across five repositories are a README and nothing else.
They are stubs waiting for someone to write the fetch.

All three working designs agree on five things, and implement each one separately:

1. **Network behind a switch.** CI is hermetic and fixtures are committed. A cargo feature, a
   separate CLI with a `NotCached` error, and out-of-band retrieval plus an attestation file are
   three spellings of one rule.
2. **A digest manifest of the publisher's exact bytes.** `source-digests.txt`, `manifest.jsonl`
   and `attestation.json` are three schemas for what `artifacts:` already records. Two of them
   hand-roll SHA-256.
3. **A polite User-Agent with a contact.** BLS returns 403 without one. Each crate defines its
   own `AGENT` constant, and none spoofs a browser.
4. **Atomic writes, and a non-200 kept as data.** `.partial` then rename; a refusal is recorded,
   not retried into silence.
5. **A registry of sources with a status.** `Wired`, `Parsed`, `Retrievable` and
   `Declared { blocked_on }` in one corpus is what the README stubs in six others are trying to
   say.

**None of them writes `artifacts:`.** Every connector bypasses `catalog-fetch`. In the corpora
that use `catalog-fetch` (152 of 172 entries in one, 32 of 118 in another), the decision records
say why the rest went around it. One reports a certificate chain `reqwest` refuses
(`UnknownIssuer` on dol.gov). Another reports that agents fetched into scratch directories and
wrote 45 entries by hand, so a 56 MB digest exists only in a commit message.

### 1.3 Why corpora do not write connectors

The stub crates say it themselves: a connector costs a crate, a dependency argument (`curl`,
`ureq` and `reqwest`+`tokio` were each chosen separately), a cache, a manifest and a fixture
discipline before it fetches one source. The template offers a single `GET` and no place to put
anything else. So a corpus either pays all of it, or fetches by hand and writes the entry
afterwards. Usually it fetches by hand.

## Proposal

### 2. The `identifier` location kind

`CATALOG_LOCATION_KINDS` gains one kind:

```yaml
location:
  - kind: identifier
    value: doi:10.1167/tvst.8.5.14
  - kind: identifier
    value: pmc:PMC6753881
    description: full text, read via Europe PMC fullTextXML
```

The value is `scheme:local-id`. The scheme names a pack's identifier, not a host. One kind keeps
the set closed. A kind per scheme would grow the set with every pack, and the 30 locations
refused today show where that ends. `catalog-location-malformed` checks that the scheme is one an
enabled pack declares, and that the local id matches the scheme's declared pattern.

A migration rewrites `kind: doi, value: X` to `kind: identifier, value: doi:X`, and `pmc`
likewise.

### 2.1 The catalog `type` set grows by four

Corpora wrote `statute` (30), `report` (59), `standard` (27) and `document` (62) because the
schema's five — `paper`, `dataset`, `api`, `database`, `other` — had no word for them. Those
four join the closed set, which stays closed: a pack's scheme declares its type from the set,
and `cmd/schema.rs` and the lint read one list.

`primary` (107 entries, one corpus) is not added. It says what standing a source has, not what
form it takes, and a primary source can be a statute, a dataset or a report. The migration
does not guess. An entry typed `primary` is reported by the schema check with the four new words
offered, and a person picks one. The long tail (`publication`, `reference`, `thesis`, `book`
and others, 25 entries) is handled the same way.

### 3. A pack

```
yidam/sources/<pack>/
  pack.toml          # schemes, resolution, transport, entry template
  entry.md           # the body a new entry starts from
  transforms/*.glu   # optional; pure, closed prelude (§6)
  fixtures/          # recorded responses; tests never touch the network
```

```toml
[pack]
name    = "scholarly"
version = "0.1.0"   # the pack's own semver; see below

[scheme.doi]
pattern  = '^10\.\d{4,9}/\S+$'
type     = "paper"
resolve  = { template = "https://api.crossref.org/works/{id}", media = "application/json" }
describe = "transforms/crossref.glu"         # metadata -> entry fields (§6)
then     = [{ scheme = "pmc", from = "describe.pmcid" }]

[scheme.pmc]
pattern = '^PMC\d+$'
resolve = { template = "https://www.ebi.ac.uk/europepmc/webservices/rest/{id}/fullTextXML", media = "application/xml" }

[transport]
contact       = "required"   # YIDAM_CONTACT goes into the User-Agent; never a browser string
min_interval  = "100ms"
auth          = []           # e.g. [{ env = "COURTLISTENER_TOKEN", header = "Authorization", prefix = "Token ",
                             #         host = "www.courtlistener.com" }]
                             # env var names and where each is sent, never values (§5)
archive       = "wayback"    # may add a pinned `id_` snapshot location (§5)

[defaults]
ttl_days = 365
```

Resolution is a template wherever a template suffices. The 86 measured `url_template` values
are that shape already: an address with an identifier's parts left as placeholders. `then` chains one identifier to another. It is
how 140 entries got their second location by hand.

Where no template reaches the file, a scheme names a page that lists it: `listing` for a
directory index, `dcat` for a publisher's DCAT-US `data.json` (#1342). A release date in the
filename, a moved address, or a fresh `<uuid>` path each defeat a template. `source add` reads
the page once and writes what it picked into the identifier, `scheme:local-id@<pin>`. A fetch
follows only the pin, so an entry stays the file that was read.

Where the identifier itself names a moving target, a scheme declares a `pin` read (#1343). A
branch, an article title and a bare `wayback:<url>` each name whatever is there today.
`source add` asks the read once and writes the version it answered into the identifier: a commit
SHA, a revision id, a capture timestamp. A fetch refuses the mutable form and never makes the
read. `archive` 0.2.0 pins `github` and `wikipedia` this way, and `wayback` too.

**A pack carries its own semver.** A pack changes on the publisher's schedule, not on
yidam's. Crossref adds a field, or a legislature moves its API to `v3`. So `version` in
`pack.toml` is the pack's own, and a corpus pins it:

```yaml
# .yidam/decisions/proposals.yml
prelude_sources:
  - scholarly@^0.1
  - archive@^0.1
  - us-oh-legislature@^0.3 from github.com/<owner>/<corpus>@<commit>
```

- `yidam-vendor-update` resolves each pin.
- It copies the pack wholesale into `.yidam/.vendor/sources/<pack>/`, the way it copies domains.
- It refuses a pin that the available version does not satisfy, rather than vendoring the nearest version.
- The vendored `pack.toml` records the exact version.
- Every reading's `by` (§6) names `<pack>@<version>` beside the transform's hash.

A pack's major version bumps when a scheme's pattern or resolution changes, since an entry's
identifier then resolves differently.

**Where packs come from.** There are three places:

- **Template packs.** The template ships generic packs in `yidam/sources/`. Each pack is
  versioned on its own, and the template carries the latest version of each.
- **A corpus's own packs.** A corpus writes packs for its own publishers in
  `.yidam/sources/<pack>/`. They are tracked and linted, and they are read before vendored ones.
  That is how a corpus carries a pack for a county auditor that the template will never ship.
- **Another corpus's pack.** A corpus can vendor a pack that a different corpus wrote. The pin
  names the repository and commit (the `from` form above), and the vendored copy records both.
  It is the same pinned-peer model `tonpa` uses for gathers.

Nothing is fetched from a pack's source at `catalog-fetch` time. Vendoring is the only step that
reaches another repository, and it is a reviewed commit.

### 4. The `source` command

One top-level command with subcommands, so the roster grows by one:

- **`yidam source list`** — enabled packs, their schemes, and each scheme's transport needs
  (`contact`, `auth`), with which of those the environment satisfies.
- **`yidam source search <pack> <query>`** — runs a pack's declared search endpoint, where it
  has one (Crossref `query`, CourtListener v4 search, the eCFR search API), and prints candidate
  identifiers. It is read-only, and it writes nothing at all.
- **`yidam source add <scheme:id>…`** — resolves each identifier, runs `describe` if the scheme
  has one, and writes a **draft** `.yidam/catalog/<slug>.md`. The draft has the identifier
  locations, the type, `ttl_days` and the pack's `entry.md` body. It is written `obtained:
  false`, since nothing has been read yet. Corpora's bodies converge on the same sections: what it
  is, what was read, what it establishes, what it does not, what else it holds unread, defects,
  access constraints and currency. So that is the template, with every section a prompt and none
  pre-answered. With `--fetch` it then runs `catalog-fetch` on the new entry, as a second commit.
- **`yidam source check`** — verifies every pack's fixtures against its transforms, offline. It
  is the gate a corpus-authored pack is held to in CI.

`source add` writes a catalog entry and nothing else. It never writes a node, and it never sets
`obtained: true`. Saying a source was read stays a person's commit, or a `catalog-fetch` that
recorded the bytes.

A pack declares its search endpoint in a `[search]` table (#1316). It gives the scheme, a
template with `{query}` and `{limit}` slots, and the paths to each result and to its id and
title. A search is read by path and needs no transform. Its fixtures are keyed by query.
`search` and `add` take `--offline`, which answers from the pack's fixtures and asks nothing.

### 5. `catalog-fetch` learns identifiers

`location.rs` gains a `Plan` arm for `identifier`. It resolves through the pack to a URL plus the
pack's transport, still without network, still refusing what it cannot follow. `transport.rs`
gains exactly the five patterns of §1.2, once, for every pack:

| Pattern | In the host |
|---|---|
| network behind a switch | `catalog-fetch` already is; `source check` and every test run offline against `fixtures/` |
| digest manifest | `artifacts:`, unchanged — the only manifest |
| contact in the User-Agent | `yidam-catalog/<ver> (+$YIDAM_CONTACT)`; a pack declaring `contact = "required"` refuses to fetch without it |
| atomic write, non-200 as data | `.partial` + rename into the cache; a 403 is recorded on the entry as a finding, not retried |
| per-host spacing and auth | `min_interval`; `auth` env vars sent as the pack declares, never written to the repository |

**Archive.** Wayback is a cross-cutting pack rather than a per-pack feature. `wayback:<timestamp>/<url>`
resolves to the `id_` form, which 165 of the measured Wayback locations already use. A pack with
`archive = "wayback"` lets `catalog-fetch --archive` look up the nearest capture through the
availability API, which is a read. It then adds that capture as a pinned location with its date
in the description. It never asks the archive to capture anything: that is a write to a service
the corpus does not own, and stays a person's act.

**What `--archive` looks up, and the date it asks for.** Bare `--archive` looks up each
identifier whose pack says `archive = "wayback"`, as before. `--archive=url` also looks up each
`kind: url` location. No pack declares a government site's plain HTML pages and PDFs, and one
derived corpus holds 103 such locations and nothing else, so `--archive` had nothing to do there
and said nothing. It is opt-in because it is one more request per address. The 200-only rule
keeps a capture of a block page out either way. A `url_template` is not looked up: its address
changes with its bindings, and a capture written for one binding would stand for all of them. An
address on `web.archive.org` is already a capture, and is not looked up again.

The lookup sends `timestamp=YYYYMMDD`, so the archive answers with the capture nearest the date
the entry's bytes were retrieved, and not the capture nearest today. That capture is the one most
likely to hold the same bytes, which is what lets a third party check a corpus's vaulted copy
against a public one. A capture taken months later, after the page changed, pins a different
document under the same entry. The date is the `retrieved:` of the record that holds the bytes
this run obtained. Bytes the entry did not hold were retrieved today, so no date is sent, and the
archive's answer is today's as before. Where the publisher declined, the date is the latest record
for the location. A location with no record sends none. The added location's description names
the date asked for beside the capture date.

When `--archive` finds no location it can look up, it says so on stderr with the count, and names
`--archive=url` when the entry holds url locations. Before, the run succeeded and said nothing.

**Whether the capture holds the same bytes.** The run reads the capture it adds, in the `id_`
form, through the pack that declares `wayback`. It records those bytes as the new location's
artifact, in the same `refresh:` commit. A later `catalog-fetch` would have read them anyway, so
this is the same download moved earlier, not a second one. The capture's digest is compared with
the source's: the bytes this run obtained, or, where the publisher declined, the latest record for
the location. The report's archived row says `matches`, and the commit body says whether the
bytes match or differ. For a PDF a match lets a third party check the vaulted copy against a
public one. For HTML the archive's crawl often differs, so a mismatch is information. It never
fails the run. A capture that cannot be read is still added, with `matches` unknown, as before
this amendment.

A matching capture carries a digest the entry already holds, so a digest is skipped only when the
entry holds it from the same location. A held record with no `from:` stands for any location, so
hand-written history is not doubled.

`wayback:<url>` pinning at `source add` (#1343) stays out. It is the pack's own pin read, a
different request, and sends no date: an entry being drafted holds no artifact to date it by.

**What the host refuses.** It sends no browser User-Agent, rotates no client, and takes no step
around a 403. One state's secretary of state refuses all automated clients, and from 2024 on the
Wayback captures of that site are captures of the refusal page. The pack for such a publisher
says `blocked = "..."` and `source list` reports it. The answer to a block is a manual export
recorded as a `file` location, which is what that corpus did.

**A credential says where it goes.** #1317 found that a bare variable name leaves the host to
guess between a header and a query parameter, and a guess about a secret is a leak. So `auth`
takes `{ env, header, prefix? }` or `{ env, query }`, and `source check` refuses a bare name. A
query credential is added to the URL as it is sent and to no URL the report or the commit holds.
A credentialed request follows redirects only on its own scheme, host and port, and so does one
to an address with a user name or password in it. A key belongs in `auth`, not in an address.

A credential also says which host it goes to. `courts` pairs a CourtListener token with
static.case.law, which takes none, and a pack-wide credential would send the token there. So an
entry takes `host`, and is read and sent only on a request to that host. Without one it goes to
the one host the pack's addresses name. A pack whose addresses reach more than one host must scope
every credential. So must a pack that binds a host from the identifier, or the identifier would
choose who receives the credential. A fetch holds a pack to both of those itself, since nothing
makes `source check` run first (decision 17). A request to a host no credential names is refused,
unless the pack's addresses write out that host and every `host` in `auth` (decision 18).
`source check` refuses a `host` that none of the addresses reach.
An unset scoped variable does not make the pack unready; the request to its host is refused with
the variable's name.

**No pack declares a bad TLS chain.** One publisher (dol.gov) serves a chain that does not verify
(`UnknownIssuer`). A pack may not declare that chain trusted or turn verification off. Either is
a step around a refusal, and it would hold for every corpus that pins the pack. Such a publisher
is fetched by hand and recorded as a `file` location, and its pack may say `blocked`. Settled in
#1317.

**A page is not the artifact.** A paged service answers one GET with its first page and HTTP
200, so the digest would name a fraction of the data. A scheme declares `paginate` (#1341): the
query parameter for the offset, the path of the record array, and how to know the last page. The
last page is known by a path such as `!exceededTransferLimit`, or by a page shorter than the size
the scheme asked for. The offset advances by the records received rather than by the size asked
for, so a host that caps lower loses nothing. The pages are joined into one JSON document and
recorded as one artifact. Without `paginate`, an answer carrying `exceededTransferLimit: true` is
refused, as a non-200 is.

A service that pages by cursor names the next page itself (#2837), and no count of records reaches
it. `paginate` declares that in one of two other forms. With `link = true` the next page is the
address in the answer's `Link` header with `rel="next"`. With `cursor` and `next`, it is the
scheme's own address with the value at the path `next` in the query parameter `cursor`. A page that
names no next page is the last. A page whose body holds no cursor and whose `Link` header names a
next page is refused, since one of the two is wrong.

Without `paginate`, an answer whose `Link` header names a `next` is refused, for a `url` location as
for a pack. Two such links are not paging. Sites send one on HTML for navigation, so an answer whose
`Content-Type` is `text/html` or `application/xhtml+xml` is recorded; an answer with no
`Content-Type` is not taken for HTML. A web archive sends `rel="next memento"` on every capture,
for the next capture in time.

The publisher's answer chooses a linked address, so it is followed only on the scheme, host and port
that answered, and never on `http` where `https` was asked. Each page is asked with the contact,
credentials and spacing of the first. A credential the service echoes in its link is dropped before
the address is reported. A fetch stops at 10,000 pages, and at a cursor that repeats. A page refused
partway records nothing, in every form: the pages before it are a fraction of the data.

### 6. Pure gluon transforms

A pack may carry logic in exactly two places, both pure:

```
describe : Parsed -> EntryDraft   -- publisher metadata -> name, type, date, second identifiers
extract  : Parsed -> Reading      -- fetched artifact   -> a derived reading (text, table)
```

These run under `gluon_arm`'s closed prelude: an allowlist of pure `std` modules, no macro
invocation, and the entry point's type checked. That prelude has no `regex` or `serde`, so
**the host parses** (JSON, XML, CSV) and marshals a typed `Parsed` value in. The transform only
maps.

**Host-side parsing.**

- JSON uses `serde_json`, which is already in the closure. CSV does not, whatever this section
  first assumed: the closure carried no CSV parser, so `csv` is a new name (#1318).
- XML is needed because Europe PMC full text, arXiv's Atom feed and eCFR all answer in it. It
  takes `quick-xml`, which was already a dev-dependency.
- XML sits behind `source-transforms`, which implies `calculators-gluon`. Measured against
  RFC-0024's bar in #1318: 3 marginal packages (`quick-xml`, `csv`, `csv-core`) and +0.12 MB on
  the release binary over `calculators-gluon` alone. `csv` has since moved into every build.
- A build without the feature gains no XML parser. A scheme whose `resolve` names an XML media
  type still fetches there. Only its `describe` and `extract` wait for the feature.

A transform cannot fetch, read a file or write a node, because the prelude does not contain
those things to refuse — the argument RFC-0042 makes for calculators, unchanged.

**What `Parsed` is.** A gluon record cannot be recursive through a derive, so a parsed document
is its tree written out in document order. `Parsed` is `{ media_type, fields }`. Each field is
`{ parent, name, path, value }`, with `parent` an index into `fields` (`-1` at the root) and
`path` every name from the root down, joined by `/`. A container's value is empty and its
children follow it. XML text is a `#text` child and an attribute is an `@name` child, so mixed
content keeps its order. A CSV row is a field named by its index, and its cells are named by the
header.

An `extract` output is recorded on the artifact as a derived reading, generalising the `text:`
reading `catalog-extract` already writes for PDFs:

```yaml
artifacts:
  - sha256: 3f1c…
    media_type: application/xml
    readings:
      - sha256: 9ab0…
        media_type: text/plain
        by: scholarly@0.1.0/transforms/epmc-body.glu@sha256:77e2…
```

`by` names the transform by content hash. So a reading is reproducible from the artifact, and a
changed transform is a changed reading, not a silent one.

A file inside a zip is a reading too (#1351). The location that names the zip lists the file
under `members:`, beside its value and never in it (decision 9). `catalog-extract` records the
member's own digest and media type, its path as `member:`, and `by: unzip`.

**Why gluon and not code a pack runs.** #460 decision 9 refused connectors that `run` a corpus's
own program, and this RFC leaves that standing. A transform is not a connector. It has no
effects, so the reasons decision 9 gave do not reach it. And it is what lets a corpus write a
pack for its own county auditor without writing a crate, which §1.3 says is the thing that stops
them.

**Why gluon is a feature.** Templates resolve most measured identifiers (§3). A pack with no
`.glu` works in a build without the engine. Transforms need `source-transforms`, and through it
`calculators-gluon`. A pack whose scheme declares `describe` degrades without the feature:
`source add` writes the draft from the template alone and names the fields it could not fill.
`source check` says it did not check the transforms, and `catalog-extract` reports the reading
it could not take as a skip.

**The feature is in the default set (#2834).** It first stayed out for RFC-0024's reasons: +71
packages and +6.8 MB for `calculators-gluon`, measured 2026-09-26. By `cli/v0.36.0` all six
shipped packs declared transforms, and the released binary ran none of them. The owner's rule on
2026-12-29 was to measure again and take the feature into `default` if it added under 10 MB and
built on every release target. Measured on `main` at `52f77ba1`, one release build per row with
and without the feature, on the runner `release.yml` gives that row:

| Release row | Packages | Binary, MB | Added, MB |
|---|---|---|---|
| `aarch64-apple-darwin` | 316 to 385 | 74.8 to 81.6 | 6.8 |
| `x86_64-apple-darwin` | 315 to 384 | 54.1 to 61.1 | 7.0 |
| `x86_64-unknown-linux-gnu` | 314 to 383 | 87.1 to 94.7 | 7.6 |
| `aarch64-unknown-linux-gnu` | 314 to 383 | 83.4 to 91.4 | 8.0 |
| `x86_64-unknown-linux-gnu`, keyword | 226 to 301 | 51.0 to 59.0 | 8.0 |
| `aarch64-unknown-linux-gnu`, keyword | 226 to 301 | 46.4 to 54.4 | 8.0 |
| `x86_64-pc-windows-msvc`, keyword | 232 to 308 | 48.4 to 54.9 | 6.5 |

A megabyte here is a million bytes. Packages are the normal and build dependencies `cargo tree`
resolves for the target, the crate itself among them. Every row built, and the largest addition
is 8.0 MB. So `default` names `source-transforms` and `calculators-gluon`, and the released
binary runs a pack's transforms and a typed calculator. A build made with
`--no-default-features` can still leave both out, and degrades as the paragraph above says.
RFC-0042's amendment records what this sets aside there.

**One unmaintained crate comes with it.** The default graph gains `instant`, through `gluon`
0.18.4, `gluon-salsa` 0.15.2 and `parking_lot` 0.11.2. RUSTSEC-2024-0384 marks it unmaintained,
and it is not a vulnerability. Nothing in this repository can shed it: `parking_lot` 0.11
requires it, `gluon-salsa` requires that `parking_lot`, and its last release is from 2020. A
`[patch]` would not reach an install of the published crate. The owner accepted it on
2026-12-29, and `deny.toml` carries a dated ignore that says what to check when it expires.

### 7. The first packs

Chosen by the measurement in §1.1, generic families first:

| Pack | Schemes | Why first |
|---|---|---|
| `scholarly` | `doi` (Crossref), `pmc` (Europe PMC), `arxiv` | ~330 entries; the 267-commit hand pipeline is this pack |
| `archive` | `wayback` | 84 entries in 6 repositories; every other pack leans on it |
| `us-federal` | `ecfr`, `govinfo`, `uscode`, `fec`, `bls`, `census` | 2–4 repositories each; stable public APIs |
| `courts` | `courtlistener`, `caselaw` | 5 repositories; v4 API needs a token, which exercises `auth` |
| `socrata` | `socrata:<host>/<dataset>`, `arcgis` | one scheme covers CDC, HRSA and city portals; `arcgis` reads feature services to their end |

The state-legislature, revised-code and state-court families have the widest spread (five to six
repositories), but every one of them is one state's. **The template ships no state pack.** These
become the first corpus-authored pack: written in one derived repository's `.yidam/sources/`,
and vendored by the others through a `from <repo>@<commit>` pin (§3). That is the acceptance
test for two claims: a corpus can carry a pack the template does not ship, and a pack written
once is used five times.

Landed in #1320: `scholarly` and `archive`, in `yidam/sources/`. `scholarly` has a fourth
scheme, `europepmc`, because Crossref names no PMCID. The DOI's `then` asks Europe PMC for the
record, and that answer names the PMCID when the full text is open access. `archive` has `ia`
and `ia-file` beside `wayback`, for Internet Archive items and their OCR text. `us-federal`,
`courts` and `socrata` are #1344.

#1344 ships the other three, each at 0.1.0, and changes three rows of the table above:

- **`socrata` does not cover CMS.** CMS runs DKAN and publishes a DCAT-US `data.json`, which a
  `dcat` resolve already reads (§3). Of the measured hosts, only `data.cdc.gov` is Socrata.
- **`socrata` gains `arcgis`.** A feature service answers in pages and says
  `exceededTransferLimit` until the last one, so the scheme declares `paginate` (§5).
- **`census` reads bulk files first.** 43 entries in 3 corpora name a file on
  `www2.census.gov`, so its templates bind vintage, product and geography. `api.census.gov`
  comes second.
- **`caselaw` reads `static.case.law`.** The Caselaw Access Project closed its API in 2024 and
  left each volume's cases as static JSON, which a template reaches without a token.

EIA, IRS, NCES, USGS and NOAA NCEI are left for `us-federal` 0.2.

#1608 ships 0.2.0, measured as 0.1 was. The derived repositories cite these agencies by file, and
no entry names `api.eia.gov`:

| Scheme | Reads | Entries / repos |
|---|---|---|
| `eia` | a file under `www.eia.gov`, such as a Form 861 zip | 13 / 5 |
| `irs` | a file under `www.irs.gov/pub`, such as an exempt-organization extract | 13 / 5 |
| `irs-990` | an e-file zip or year index under `apps.irs.gov/pub/epostcard/990/xml` | 9 / 4 |
| `nces` | a CCD, IPEDS or PSS data file under `nces.ed.gov` | 3 / 2 |
| `ncei` | a file under `www.ncei.noaa.gov`, in `pub/data` or `data`, such as a GHCN-Daily station | 4 / 1 |

Each is a template over a path, as `census` is. **USGS waits.** One repository cites it, across
five services that share no shape. A filing inside a 990 zip waits too, as census granules do.

#1682 ships `legislation-uk` 0.1.0, the first pack outside the United States. `legislation`
reads an Act or instrument in its latest revised text, and `legislation-at` reads it at a date.
EU-derived types are refused. Its `[licence]` table states the Open Government Licence v3.0
(decision 16).

### 8. Two read-only MCP tools

The measured workflow is an agent adding sources: 267 one-entry commits, each co-authored by
one. So the search half of §4 is offered to agents directly. The contract (`mcp-contract.json`)
gains two read-only tools and a minor version:

- **`search_sources { pack, query, limit? }`** — the same as `source search`. Returns candidate
  identifiers with the pack's `describe` summary where the build has transforms, and the raw
  title otherwise.
- **`resolve_source { identifier }`** — the draft entry `source add` would write: frontmatter,
  locations after `then` chaining, and the body template. Nothing is written. It reports which
  transport needs (`contact`, `auth`) the server's environment does not satisfy.

No tool writes. Adding an entry is a commit, and stays `source add` on the CLI. An agent that
has `resolve_source`'s draft in hand runs `source add` exactly as a person would. A write-tier
`add_source` under RFC-0029 is left for a later RFC, once the read tools have been used.

All three servers implement the two tools under RFC-0005's parity rule. A server whose
environment has no network returns the pack's fixtures marked as such, not an error, so the
tools are testable offline like `source check`.

Landed in #1319 at contract 0.28.0, under a `sources` capability that is true when the corpus
enables a pack. "No network" is declared, not detected: `[serve] offline_sources = true`. The
marker is `answered`, which the CLI already reports (decision 8). `corpus-sourced/` holds the
parity cases each server answers.

## What this does not touch

- **Nodes.** No pack, transform or subcommand writes one. RFC-0026's invariant is the reason the
  transform is pure, not a rule a pack is trusted to keep.
- **#460 decision 9.** A `kind = "connector"` capability is still refused by `run`. A pack
  is not a capability.
- **An MCP write tool.** §8 adds two read tools and no write. `add_source` waits for its own RFC.
- **Moving bytes between cluster pods** (#1224). `catalog-fetch` on a cluster is unchanged.
- **Getting past a block.** The host takes no step around a publisher's refusal (§5).

## Migration & compatibility

- **Template:** `directories.md` documents `identifier`, packs and `prelude_sources`. The
  bootstrap skill's first-catalog-entry step offers `source search` / `source add` for enabled
  packs.
- **Tooling:** one new command, an extended `catalog-fetch`, an extended
  `catalog-location-malformed`, the `doi`/`pmc` → `identifier` migration, and four more catalog
  types. An entry with no identifier location behaves exactly as today.
- **MCP contract:** a minor bump for `search_sources` and `resolve_source`. It is taken when the
  implementing PR lands, not here, because two branches can each claim the same contract number.
- **Adoption:** a corpus opts in by listing packs. One that lists none sees no change except
  that 30 locations it wrote as `doi`/`pmc` now migrate instead of warning.
- **Existing connector crates** keep working. A corpus that moves one onto a pack drops its own
  manifest for `artifacts:`, which the corpora that use `catalog-fetch` already did.

## Alternatives considered

- **A location kind per scheme** (`kind: doi`). This is what corpora wrote. It grows a closed set
  with every pack, and a lint over the set cannot tell an unknown scheme from a typo.
- **Packs as Rust, compiled in behind features.** Every pack would be a release of yidam, and a
  corpus could not write one. That is §1.3's barrier, moved upstream.
- **Packs as programs a corpus runs** (a `connector` capability, made runnable). This reverses
  #460 decision 9, and puts an effectful program on the path between a publisher and the record
  of what it served.
- **Lift one corpus's `connect` crate.** It is the most complete of the three. But it keeps a
  manifest beside `artifacts:` rather than in it, and its registry is Rust, which brings back
  the second alternative.

## Decisions

Settled in review on 2026-10-01. These were this RFC's open questions.

1. **Catalog `type`:** the closed set gains `statute`, `report`, `standard` and `document`.
   `primary` is a standing, not a form, and is resolved by hand (§2.1).
2. **XML parsing:** `quick-xml` on the host, behind the transform feature, measured against
   RFC-0024 when it lands (§6). Landed in #1318 as `source-transforms`, with `csv` beside it.
3. **MCP:** in this RFC, as two read-only tools, `search_sources` and `resolve_source`. No write
   tool (§8).
4. **Pack versioning:** each pack carries its own semver, and a corpus pins it in
   `prelude_sources` (§3).
5. **Per-state packs:** written by a corpus, and shared between corpora by a pinned
   repository and commit. The template stays state-neutral (§7).
6. **A range at a commit is checked, not resolved.** A `from` pin takes a range, as a template
   pin does. A commit holds one `pack.toml`, so the range is checked against that version and
   a mismatch refuses the re-vendor. Nothing walks the other repository's history for a
   satisfying commit. Settled in #1315 (§3).
7. **TLS:** no pack may declare a known-bad certificate chain trusted. Such a publisher is a
   manual `file` location. Settled in #1317 (§5).
8. **An offline answer is marked.** Every `search_sources` and `resolve_source` response carries
   `answered`: `network`, `fixture`, or null where nothing was asked. An identifier being a
   fixture's own does not tell a caller that the list was not the publisher's answer today.
   Settled in #1319 (§8).
9. **A location never names a member inside a file.** A location names the bytes a fetch
   reads. A file inside `oh2010.sf1.zip` is read from the zip, so the location names the zip.
   `source check` refuses a template or listing that carries a `#`, and a pin may not carry
   one. Settled in #1342 (§3).
10. **A member is named beside the location, and read as a reading.** A location may list
    `members:`, paths inside the zip it names. `catalog-extract` unpacks each into the cache.
    It records each as a reading of the zip with its own `sha256` and `media_type`, a `member:`
    path, and `by: unzip`. A path with `..` or an absolute prefix is refused. So are a member
    over 1 GiB, more than 10,000 entries, zip64, and encryption. Settled in #1351 (§6).
11. **An archive lookup asks for the date of the bytes, and a url on request.** `--archive` sends
    `timestamp=` from the `retrieved:` of the record holding the bytes the run obtained, and
    today's answer where there is none. `--archive=url` adds `kind: url` locations; a
    `url_template` is not looked up. A run that finds nothing to look up says so on stderr. The
    digest comparison is decision 12, and `source add`'s pin read sends no date. Settled in #1366
    (§5).
12. **A capture is read when it is added, and compared with the source's bytes.** `--archive`
    records the capture's `id_` bytes as the added location's artifact in the same commit. The
    report and the commit body say whether they equal the source's. A mismatch never fails the
    run, and a capture that cannot be read is added unverified. Comparing two recorded digests
    later was the alternative. It needs a link between a `wayback:` location and its source,
    which only the description carries. Settled in #1589 (§5).
13. **The last three first packs ship at 0.1.0, as measured and not as first listed.** `socrata`
    is CDC, HRSA and city portals, plus an `arcgis` scheme that pages. CMS is a `dcat` catalog.
    `census` templates bulk files before the API, and `caselaw` reads the static volumes CAP
    left. EIA, IRS, NCES, USGS and NOAA NCEI are `us-federal` 0.2. Settled in #1344 (§7).
14. **A credential is sent only to its host.** An `auth` entry takes `host`, and a pack reaching
    more than one host must give every entry one. Pack-wide credentials were the alternative;
    they send one publisher's key to every other host the pack reaches. Settled in #1596 (§5).
15. **`us-federal` 0.2 reads files by path, because corpora cite files.** `eia`, `irs`,
    `irs-990`, `nces` and `ncei` each template a path on one host. The agencies' APIs were the
    alternative; no derived entry names one. USGS waits until a second corpus cites it. Settled
    in #1608 (§7).
16. **A pack may state its publisher's licence, for a reader.** An optional `[licence]` table
    gives name, SPDX id, URL, attribution and exclusions, and `source list` shows it. It does not
    set `redistributable`. A licence field on each entry was the alternative; every entry from
    one publisher would repeat it. `legislation-uk` is the first pack to state one. Settled in
    #1682 (§3, §7).
17. **An identifier never chooses who receives a credential.** A credential with no `host` is sent
    only where every address in the pack names one host, written out. A pack that binds a host
    from the identifier must scope each credential, and may name a host its bound address can be
    filled to read. The fetch refuses an unscoped credential wherever `source check` does. Sending
    that request without the credential was the alternative; the publisher's answer to an anonymous
    request would be recorded as the source. A host is matched without its port (§5).
18. **A scope that does not match is an error.** Where a pack scopes its credentials and none names
    the host asked, the fetch refuses, names both hosts and exits 1. Sending the request without a
    credential was the alternative, and #2867 shipped it; a wrong scope then fetched anonymously.
    A pack says a host takes no credential by writing it out in an address, as `courts` does for
    static.case.law. That request goes without one only where every `host` in `auth` is written
    out too. One that is not may misspell the host asked, and `https://{host}/…` can be filled to
    read any misspelling. A pack that declares no credential is unchanged. Settled in #2901 (§5).
19. **A page names the next one, and only its own origin is followed.** `paginate` takes the
    `Link: rel="next"` header, or a cursor in the body and the parameter it goes in. A linked
    address is followed only on the scheme, host and port that answered. Without `paginate`, an
    answer that is not HTML and links a next page is refused. A page refused partway records
    nothing. Settled in #2837 (§5).
20. **A re-fetch supersedes when its text changes, not its bytes.** The digest alone was the rule,
    and a build date or a nonce then owed every citing node a re-read at each fetch. XML
    is compared by its names, attributes and text, and HTML by its text, `alt`, `value`, table
    cells and JSON scripts. XML and JSON leave out the paths a scheme lists in `ignore`, where
    `@name` is an attribute; JSON is compared only where a scheme lists some. Where either side has no reading, the digest decides. The new
    record names the one it matches in `same_text_as:`, because the clock is computed on machines
    that hold neither artifact. Any other change to an HTML page, such as a link's
    target, is reported and does not supersede. Settled in #2838 (§5).

## Open questions

None. The last, whether an offline MCP answer carries a marker, is decision 8.
