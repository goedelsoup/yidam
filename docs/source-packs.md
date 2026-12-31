# Source packs

*Fetch a catalog source by its identifier, through a pack that says how its publisher answers.*

A catalog entry can name a source by identifier, such as `doi:10.1167/tvst.8.5.14`.
A **source pack** says how one family of identifiers resolves to an address.
It also says how to ask that publisher politely, and how to read its answers.
One pack serves every corpus that pins it, so nobody writes a connector twice.
[RFC-0048](rfcs/0048-source-packs.md) gives the reasoning.

The template ships six packs in `yidam/sources/`. A corpus can also write its own, or pin one another corpus wrote.

| Pack | Schemes | Reads |
|---|---|---|
| `scholarly` | `doi`, `europepmc`, `pmc`, `arxiv` | Crossref metadata, Europe PMC full text, the arXiv API |
| `archive` | `wayback`, `ia`, `ia-file`, `github`, `wikipedia` | Wayback Machine snapshots, Internet Archive items, GitHub files at a commit, Wikipedia revisions |
| `courts` | `courtlistener`, `caselaw` | CourtListener clusters, opinions and dockets, the Caselaw Access Project's static volumes |
| `socrata` | `socrata`, `socrata-rows`, `arcgis` | Socrata datasets on any portal, ArcGIS feature layers |
| `us-federal` | `ecfr`, `govinfo`, `govinfo-pdf`, `uscode`, `fec`, `fec-filing`, `bls`, `census`, `census-api`, `eia`, `irs`, `irs-990`, `nces`, `ncei` | CFR sections by date, GovInfo packages, US Code titles, FEC committees and filings, BLS series, Census files and queries, and EIA, IRS, NCES and NCEI files |
| `legislation-uk` | `legislation`, `legislation-at` | UK Acts and statutory instruments from legislation.gov.uk, latest or as at a date, whole or by section |

One `doi:` reaches the full text when Europe PMC holds it open access.
The DOI's describe names a `europepmc:` location for the same DOI.
That one asks Europe PMC for the record, and names a `pmc:` location when the full text is open.
A DOI Europe PMC does not index still gets the `europepmc:` location, which leads nowhere.
`scholarly` requires `YIDAM_CONTACT`, and waits three seconds between requests to one host, as arXiv asks.

An `ia:` item names its OCR text as an `ia-file:` location, when it has one.
`archive` is also what `catalog fetch --archive` needs: it declares `wayback`.
A `github:` file and a `wikipedia:` article are each pinned to one version when added.

A `courtlistener:` cluster names its first sub-opinion and its docket as `courtlistener:` locations.
`courts` needs `COURTLISTENER_TOKEN` for CourtListener, and sends it nowhere else.
A `caselaw:` case, such as `caselaw:us/347/0483-01`, needs no token.

A `socrata:` dataset, such as `socrata:data.cdc.gov/bi63-dtpu`, reads the dataset's metadata.
That names its rows as a `socrata-rows:` location, read page by page to the last row.
The rows are read from the portal the metadata's `dataUri` names, which is the dataset's home portal.
Only a tabular dataset has rows; a file or map asset's rows read fails with a 403.
An `arcgis:` layer is read the same way, until the service stops saying there are more.
Its features are read in `OBJECTID` order.
A layer that does not page answers every offset with its first page, and the fetch stops at the repeat.

An `ecfr:` section is read as it stood on a date, such as `ecfr:2024-01-01/40/60.1`.
A `govinfo:` package, such as `govinfo:PLAW-118publ1`, names its PDF as a `govinfo-pdf:` location.
A `uscode:` title, such as `uscode:42`, is pinned to the current release point's zip when added.
`us-federal` needs `FEC_API_KEY` for the FEC and `CENSUS_API_KEY` for `census-api:`, and sends each only to its own API.
`BLS_API_KEY` is optional. A `census:` file under www2.census.gov needs no key.
`eia:`, `irs:`, `nces:` and `ncei:` each name a file by its path, and need no key.
An `irs-990:` names a year and one index or zip, such as `irs-990:2025/index_2025.csv`.

A `legislation:` identifier is an Act or instrument in its latest revised text, such as `legislation:ukpga/2018/12/section/1`.
A `legislation-at:` identifier is the same text as it stood on a date, such as `legislation-at:ukpga/2018/12/section/1@2019-01-01`.
`@enacted` and `@made` name the text as first passed or made.
Prefer the dated form for a quote, because the latest text moves with each amendment.
EU-derived types such as `eur` are refused, and Acts cited by regnal year are not addressed.
`legislation-uk` requires `YIDAM_CONTACT`, and waits five seconds between requests, as legislation.gov.uk asks.
Its text is Crown copyright under the Open Government Licence v3.0, which its `[licence]` table states.

## Name a source by identifier

Write the location as `kind: identifier`, with a `scheme:local-id` value:

```yaml
location:
  - kind: identifier
    value: doi:10.1167/tvst.8.5.14
  - kind: identifier
    value: pmc:PMC6753881
```

The scheme is the text before the first colon. `catalog fetch` resolves it through the enabled pack that declares it.
An identifier in a scheme no pack declares is passed over, and nothing fails.

Once a corpus enables any pack, `catalog-location-malformed` holds each identifier to the packs.
It reports a scheme no enabled pack declares, and a local id the scheme's `pattern` refuses.
For a scheme a template pack declares, the finding names that pack. A corpus with no packs sees no change.

An entry written with `kind: doi` or `kind: pmc` is reported by `catalog-location-malformed`. Rewrite it
as `kind: identifier`, with the scheme in front of the value. Where the value is a URL, use `kind: url`.

## Find and add a source

`yidam source list` prints each enabled pack and its schemes.
It also says which of the transport's variables are set.

Find an identifier with the pack's search endpoint, then draft its entry:

```sh
yidam source search scholarly "visual acuity reading speed"
yidam source add doi:10.1167/tvst.8.5.14 --fetch
```

`source add` commits a draft `.yidam/catalog/<slug>.md` as `catalog:`.
The draft is `obtained: false`, with the pack's `entry.md` as its body.
`--fetch` then runs `catalog fetch` on it, as a second commit.
Neither command writes a node.

A bibliography you already keep can be drafted in one step:

```sh
yidam source import references.bib
```

`source import` reads BibTeX or CSL-JSON, and asks no publisher.
Each record's DOI is resolved through the pack that declares `doi`.
The drafts go on a `propose/import/…` branch, and each refused record is named.
[The CLI reference](cli-reference.md#source-packs) says what it refuses.

## Use a pack another corpus wrote

Pin each pack under `prelude_sources` in `.yidam/decisions/proposals.yml`:

```yaml
prelude_sources:
  - scholarly@^0.1
  - us-oh-legislature@^0.3 from github.com/<owner>/<corpus>@<40-hex commit>
```

1. Write `<pack>@<range>` for a pack the template ships.
2. Write `<pack>@<range> from <repo>@<commit>` for a pack another corpus wrote.
3. Run `mise run yidam-vendor-update`.
4. Run `yidam source check` to confirm each copy matches its pin.
5. Commit the copies under `.yidam/.vendor/sources/`.

A range is `^X.Y`, `~X.Y.Z`, `=X.Y.Z` or a bare `X.Y`. The bounds are cargo's.
A bare range means `^`, as in `Cargo.toml`.
The commit is the full 40-character SHA. A short one can come to name a different commit.

A commit holds one version of a pack. So a `from` range is checked against it, never resolved.
The update writes a `[vendored]` table onto each copy. It records the pin, the origin and the commit.

### What the update refuses

The update checks every pin before it touches anything. One refusal leaves the repository unchanged.

It refuses a pin when:

- the pin is neither of the two forms above
- the pin names no range
- the pack name is not lowercase letters, digits and `-`, starting with a letter
- the same pack is pinned twice
- a `from` pin does not end in a 40-character commit
- the commit cannot be checked out
- that repository has no pack of that name
- the pack's version does not satisfy the range
- the named corpus only vendored the pack; pin the corpus that wrote it

It also stops when it cannot read the list, and the message gives the line.

No `prelude_sources`, or no proposals file, vendors no packs.

## Write your own pack

Put a pack your corpus writes in `.yidam/sources/<pack>/`:

```
.yidam/sources/scholarly/
  pack.toml          # schemes, resolution, transport, defaults, fixtures
  entry.md           # the body a new catalog entry starts from
  transforms/*.glu   # optional describe and extract scripts
  fixtures/          # recorded responses, checked offline
```

An authored pack is read before a vendored pack of the same name.
The vendored copy stays on disk, and `source check` reports it as shadowed.

A pack name is lowercase letters, digits and `-`, starting with a letter.
The directory name and `[pack] name` must match, because a pin names the directory.

A complete manifest:

```toml
[pack]
name        = "scholarly"
version     = "0.1.0"
description = "Papers by DOI and PMCID"

[scheme.doi]
pattern  = '^10\.(?P<registrant>\d{4,9})/\S+$'
type     = "paper"
resolve  = { template = "https://api.crossref.org/works/{id}", media = "application/json" }
describe = "transforms/crossref.glu"
then     = [{ scheme = "pmc", from = "describe.pmcid" }]

[scheme.pmc]
pattern = '^PMC\d+$'
type    = "paper"
resolve = { template = "https://www.ebi.ac.uk/europepmc/webservices/rest/{id}/fullTextXML", media = "application/xml" }
extract = "transforms/europepmc-body.glu"

[transport]
contact      = "required"
min_interval = "100ms"
auth         = [{ env = "CROSSREF_TOKEN", header = "Crossref-Plus-API-Token", prefix = "Bearer " }]
archive      = "wayback"

[defaults]
ttl_days = 365

[fixtures]
"doi:10.1167/tvst.8.5.14" = "crossref-tvst.json"
"pmc:PMC6753881"          = "europepmc-pmc6753881.xml"
```

## Manifest keys

Every table refuses a key it does not know. A misspelt key is an error, not a silent default.

### `[pack]`

| Key | Required | Value |
|---|---|---|
| `name` | yes | The pack name. Must equal the directory name. |
| `version` | yes | The pack's own semver, `MAJOR.MINOR.PATCH`. No pre-release or build suffix. |
| `description` | no | One line saying what the pack resolves. |

### `[scheme.<name>]`

One table per scheme. A scheme name is lowercase letters, digits and `-`, starting with a letter. `http` and `https` are refused.

| Key | Required | Value |
|---|---|---|
| `pattern` | yes | A regular expression the local id must match, anchored `^…$`. Its named groups are template slots. |
| `type` | yes | The catalog `type` an entry from this scheme takes. One of the catalog types below. |
| `resolve.template` | one of three | An `http(s)` address. Slots are `{id}` and each named group of `pattern`. At least one slot. |
| `resolve.listing` | one of three | An `http(s)` page whose links name the files. Slots as for `template`. Needs `match`. |
| `resolve.dcat` | one of three | A bare host. Its catalog is `https://<host>/data.json`. |
| `resolve.match` | with `listing` | A regular expression, anchored `^…$`, that a listed name must match. Slots are bound escaped. |
| `resolve.pick` | no | `only`, the default, or `latest`. `latest` compares runs of digits as numbers. |
| `resolve.media` | no | The media type the publisher answers in. Required when the scheme has a transform and fixtures. With `dcat`, a distribution must declare it. |
| `describe` | no | `transforms/<name>.glu`: publisher metadata to a draft entry. |
| `extract` | no | `transforms/<name>.glu`: a fetched artifact to a reading. |
| `then` | no | A list of `{ scheme, from }`. Each names a scheme in this pack, and `from = "describe.<key>"`. |
| `pin` | no | A table that pins a mutable identifier to one version. See [When an identifier names a moving target](#when-an-identifier-names-a-moving-target). |
| `paginate` | no | A table that reads a paged answer to its end. See [When a service answers in pages](#when-a-service-answers-in-pages). |
| `ignore` | no | A list of paths a re-fetch leaves out of its comparison. See [When only a timestamp changes](#when-only-a-timestamp-changes). |

A `then` names the next identifier a source leads to, such as a DOI's PMCID.
Its `from` reads an identifier the scheme's `describe` returns.
`source check` holds each `then` to that. `source add` follows each `then`, and the identifiers it names become the entry's further locations.

The catalog types are `paper`, `dataset`, `api`, `database`, `statute`, `report`, `standard`, `document` and `other`.

### `[transport]`

| Key | Default | Value |
|---|---|---|
| `contact` | `"optional"` | `"required"` skips every fetch through this pack unless `YIDAM_CONTACT` is set. |
| `min_interval` | none | The least time between two requests to one host in a run: `<n>ms` or `<n>s`. |
| `auth` | `[]` | Credentials, each named by its environment variable. See below. |
| `archive` | none | `"wayback"` lets `catalog fetch --archive` pin a Wayback capture. The only value. It also needs an enabled pack declaring the `wayback` scheme. |
| `blocked` | none | Why this publisher cannot be fetched at all. Its identifiers are refused with this reason. |

Every request sends `User-Agent: yidam-catalog/<version>`.
Set `YIDAM_CONTACT` to an email address or URL, and it is appended as `(+<contact>)`.
A pack cannot set the User-Agent, and no credential may be sent in it.

Each `auth` entry takes one of two forms:

| Form | Sends the credential |
|---|---|
| `{ env = "VAR", header = "Name" }` | In that request header. |
| `{ env = "VAR", header = "Name", prefix = "Token " }` | In that header, after the prefix. |
| `{ env = "VAR", query = "param" }` | As that query parameter. Takes no `prefix`. |
| Either, with `host = "api.example.org"` | Only on a request to that host. |

`env` is an uppercase variable name, never the value.
A bare name such as `auth = ["VAR"]` is refused, because it does not say where the credential goes.
No credential reaches the report, the entry or the commit.
A request with a credential follows redirects only on its own scheme, host and port.
So does a request to an address with a user name or password in it.
Write a key in an `auth` entry, not in an address.

A pack whose addresses reach more than one host must give every entry a `host`.
Otherwise one publisher's key would be sent to all of them.
So must a pack that takes a host from the identifier, as `https://{host}/…` does.
Otherwise the identifier would choose who receives the key.
A fetch refuses such a pack too, and sends nothing.
For a credential that several tenants or subdomains take, write one entry for each `host`.
A `host` covers every port on it.

A request to a host no entry names is refused, and the refusal names both hosts.
`catalog fetch` then exits 1. Case and port do not count, and a trailing dot does.
A host the pack writes out in an address is asked without a credential, as `courts` does for `static.case.law`.
That needs every `host` in `auth` to be written out in an address too.
Otherwise the `host` may be a misspelling, and the request is refused.
To read public tenants beside a private one, put them in a pack with no `auth`.

`host` is a DNS name of lowercase ASCII letters, digits, hyphens and dots.
An IPv6 literal or a Unicode name there is refused.
A `host` is compared as text with the host the address writes, with its ASCII letters lowercased.
Neither side is converted. So an `xn--…` `host` matches an address that writes the punycode form,
and not one that writes the Unicode form.

`source check` also refuses a `host` that none of the pack's addresses reach.
A slot in a host reaches any name it can be filled to read.
So with `https://{host}/…`, `source check` passes a misspelt `host`.
`catalog fetch` then refuses the request, unless another entry goes to that host.
It then sends that entry's credential and says nothing of the misspelt one.
An unset scoped variable leaves the pack ready, and only a request to its host is refused.

Use `blocked` for a publisher that refuses automated clients.
Fetch it by hand, and record the export as a `kind: file` location.

### `[defaults]`

| Key | Value |
|---|---|
| `ttl_days` | The `ttl_days` a new entry from this pack starts with. |

`source add` writes `ttl_days` into the draft entry it commits.

### `[licence]`

An optional table for the publisher's terms, as the publisher states them.

| Key | Value |
|---|---|
| `name` | The licence's name, such as `Open Government Licence v3.0`. |
| `id` | Its SPDX identifier, such as `OGL-UK-3.0`. |
| `url` | Where the publisher states the licence. |
| `attribution` | The statement a reuser includes. |
| `exclusions` | Optional. What the licence does not cover, one item each. |

`source list` shows the table under the pack, and `--format json` gives it as `licence`.
A pack without the table shows no licence, and its `licence` is `null`.
A key outside these five fails the manifest, naming the pack and the key.
The table is for a reader, and nothing reads it to decide what may leave this machine.
`source check` does not read it, and no artifact's `redistributable` is derived from it.

Over MCP, `search_sources` and `resolve_source` carry the same table as `licence`, or `null`.
See [the MCP server](mcp-server.md#asking-a-source-pack-and-writing-nothing).

Only `legislation-uk` ships a table. Each of the other five says why in its manifest:

- `us-federal`: works of the United States government are public domain. That is a status, with no licence text or attribution.
- `courts`: opinions are public domain, but CourtListener's terms govern its API and metadata. CAP's volumes state their own.
- `scholarly`: each paper has its own licence, such as CC BY or all rights reserved. Crossref's `license` field names it.
- `socrata`: each dataset states its own `license`, or its service's terms of use, on any portal.
- `archive`: each item states its own `rights`, or the original publisher's terms apply.

Where the terms vary by record, the entry's author writes them under its access constraints.

### When no template reaches the file

Some publishers move their files. NOAA dates each file by its release, and CMS writes a new path each time.
For these, set `listing` or `dcat` in place of `template`:

```toml
[scheme.climdiv]
pattern = '^[a-z]+$'
type    = "dataset"
resolve = { listing = "https://www.ncei.noaa.gov/pub/data/cirs/climdiv/", match = '^climdiv-{id}-v1\.0\.0-\d{8}$', pick = "latest" }

[scheme.cms]
pattern = '^[0-9a-f-]{36}$'
type    = "dataset"
resolve = { dcat = "data.cms.gov", media = "text/csv" }
```

A listing's candidates are its links on the page's own host.
A catalog's are the `downloadURL`s of the one dataset whose `identifier` names the local id.
`match` and `pick` then choose one name.

`source add` reads the page and writes the name into the identifier, after an `@`:

```yaml
  - kind: identifier
    value: climdiv:pcpndv@climdiv-pcpndv-v1.0.0-20261001
```

This name is the pin. It is relative to the page's directory, or an absolute path on its host.
`catalog fetch` follows only the pin, and never reads the page.
So an entry stays the file that was read. An identifier with no pin is skipped, with a message.
Add the source again to read the page anew. `source add` finds the entry already written.

A lookup scheme has no `describe`. Its `extract` reads the pinned file.

A pack cannot set `redistributable`, and a pack that tries fails to load.
Whether bytes may leave this machine is a licence for one source.
Write `redistributable: true` on that artifact's record, in the entry.

### When an identifier names a moving target

Some identifiers name whatever the publisher holds today.
A branch moves, an article is edited, and the Wayback Machine keeps capturing a page.
A location names one version, so such a scheme declares a `pin` table:

```toml
[scheme.wikipedia]
pattern = '^(?P<lang>[a-z][a-z-]*)/(?P<title>[^\s@#]+)@(?P<pin>\d+)$'
type    = "document"
resolve = { template = "https://{lang}.wikipedia.org/w/index.php?oldid={pin}&action=raw" }

[scheme.wikipedia.pin]
mutable = '^(?P<lang>[a-z][a-z-]*)/(?P<title>[^\s@#]+)$'
read    = "https://{lang}.wikipedia.org/w/api.php?action=query&prop=revisions&rvprop=ids&format=json&formatversion=2&titles={title}"
media   = "application/json"
value   = "query/pages/0/revisions/0/revid"
pinned  = "{lang}/{title}@{pin}"
```

| Key | Value |
|---|---|
| `mutable` | A regular expression, anchored `^…$`, for the mutable local id. Its named groups are slots. |
| `read` | An `http(s)` address. Each slot is bound percent-encoded. |
| `media` | The media type `read` answers in. |
| `value` | The path of the version in the answer, written as a `[search]` path. |
| `pinned` | The pinned local id. Slots are `mutable`'s groups, and `{pin}` for the value read. |

The scheme's `pattern` admits only the pinned form. Its group `(?P<pin>…)` is the value read.
`source add wikipedia:en/Allen_County,_Ohio` asks `read` once, and writes the pinned identifier:

```yaml
  - kind: identifier
    value: wikipedia:en/Allen_County,_Ohio@1375157827
```

`catalog fetch` refuses the mutable form, and says how to pin it.
It never asks `read`. Two pins of one source are one source to `source add`.

### When a service answers in pages

Some services answer a query with its first page, and HTTP 200.
ArcGIS stops at the layer's `maxRecordCount`, and sets `exceededTransferLimit: true`.
Socrata stops at 1,000 rows, and says nothing.
GitHub sends a `Link` header that names the next page.
Others put a cursor for the next page in the body.
A scheme for such a service declares `paginate`:

```toml
[scheme.arcgis]
pattern  = '^(?P<host>[a-z0-9.-]+)/(?P<layer>[A-Za-z0-9_/]+/\d+)$'
type     = "dataset"
resolve  = { template = "https://{host}/{layer}/query?where=1%3D1&outFields=*&f=json", media = "application/json" }
paginate = { offset = "resultOffset", items = "features/*", until = "!exceededTransferLimit" }
```

Exactly one of three forms says how the next page is asked for:

| Form | The next page |
|---|---|
| `offset` | The same address, with the number of records read so far in this query parameter. |
| `link = true` | The address in the answer's `Link` header with `rel="next"`. |
| `cursor` and `next` | The same address, with the value at the path `next` in the query parameter `cursor`. |

| Key | Required | Value |
|---|---|---|
| `items` | yes | The path of the record array in a page, ending in `/*`. `*` alone is a page that is an array. |
| `until` | with `offset` only | A path in a page. The page is the last when it is true. A leading `!` makes it last when it is not true. |
| `limit` | with `size` | The query parameter that asks for a page size. |
| `size` | with `limit` | The page size to ask for. |

The `offset` form needs `until`, or `limit` and `size`. Without `until`, a page shorter than `size` is the last.
Socrata's form is `{ offset = "$offset", limit = "$limit", size = 1000, items = "*" }`.

The offset grows by the records each page held, so a host's lower cap loses nothing.

The cursor forms are:

```toml
paginate = { link = true, items = "*" }
paginate = { cursor = "after", next = "meta/next_cursor", items = "data/*" }
```

The first request is the scheme's address as written, so put a page size there.
A page with no next link is the last. So is one where `next` is absent, `null` or empty.
Test the `next` path on a source of more than one page.
A wrong path reads like a last page, so only the first page is recorded.
`next` and `until` must each name one value beside the records, not inside the array `items` names.
`source check` and `catalog fetch` refuse a path inside it, one that leads to it, and one that holds a `*`.
So a page that is an array takes neither.

Some services send a cursor on every page, and mark the end with an empty page or `has_more: false`.
No form reads such a service yet.
`catalog fetch` refuses it and records nothing: the cursor repeats, or the pages do not end.

A next link is followed only on the scheme, host and port that answered.
It is asked with the same contact, spacing and credentials as the first page.

`catalog fetch` stops after 10,000 pages, and refuses a cursor that repeats.
Where any page is refused, nothing is recorded, not even the pages before it.
A last page that says `exceededTransferLimit: true` is refused too, in every form.

`catalog fetch` joins the pages into one JSON document, and records one artifact.
The last page's `until` or `next` value is kept, so the document does not say it was cut short.
A single page is recorded as it arrived.

Without `paginate`, `catalog fetch` refuses an answer with `exceededTransferLimit: true`.
It also refuses one whose `Link` header names a `next`. This holds for a plain `url` too.
The refusal is a finding on the entry, and nothing is recorded.
An HTML answer is not refused for its `Link` header, since sites send one for navigation.
An answer is HTML when its `Content-Type` is `text/html` or `application/xhtml+xml`.

### When only a timestamp changes

Many publishers write a build date or a nonce into every response.
Its digest then changes on each fetch, and its content does not.
So `catalog fetch` compares the text of the new bytes with the latest record of the same source.
Where both read the same, the new record names the earlier one in `same_text_as:`.
No citing node is then owed a re-read.
The report says `bytes changed, text did not`.

| Format | What is compared |
|---|---|
| XML | Element names, attribute names and values, and text. |
| HTML and XHTML | The text, the `alt` and `value` attributes, the place of tables, cells and form controls, and scripts typed as JSON. |
| JSON | Every key and value, without the paths in `ignore`. Without an `ignore`, JSON is not compared. |
| Anything else | Nothing. A new digest is a new version. |

The media type the server declared picks the format, and the document confirms it:

- An answer served as `text/html` must have an HTML `DOCTYPE`, or `<html>` as its first tag. Any other is not read, since it may be XML.
- An answer served as XML is read as XHTML where its root is `html` in the namespace `http://www.w3.org/1999/xhtml`. Any other is read as XML.

What each format compares:

- **In XML**, whitespace, comments and processing instructions do not count. Nor does the order of attributes. A namespace declaration such as `xmlns:dc` is an attribute like any other.
- **In HTML**, a script typed as JSON is content. Its type is `application/json`, `text/json`, or one that ends in `+json`. Every other script is left out, and so is every style and comment.
- **No other HTML attribute counts.** A change to `href`, `datetime`, `colspan`, a `<meta>` tag's `content` or an `<ol>` tag's `start` does not supersede.
- A hidden input's `value` counts. A page that writes a new token into one supersedes on every fetch.
- Whitespace in HTML is collapsed, except inside `<pre>`. There the name of every tag counts too.

A document that cannot be read supersedes by its digest.
That covers a parse failure, a document with nothing to compare, and a file over 64 MiB.
It also covers bytes that are not UTF-8, or that the server or the document declares in another encoding.
So does a fetch on a machine whose cache no longer holds the earlier bytes.

An RSS feed states when it was built, as text. Name that element in `ignore`:

```toml
[scheme.advisories]
pattern = '^[a-z-]+$'
type    = "document"
resolve = { template = "https://example.org/feeds/{id}.rss", media = "application/rss+xml" }
ignore  = ["rss/channel/lastBuildDate", "rss/channel/item/guid/@isPermaLink"]
```

- A path starts at the root, and `/` joins its names.
- In XML each name is an element's, with its prefix. A last name of `@name` is an attribute, and `@*` is every attribute of that element.
- In JSON each name is an object's key or an array's index, such as `meta/generated` or `rows/0/at`.
- `*` is any one element, key or index. It is never an attribute.
- A path to an element or a key leaves out all that is under it.
- A path that matches nothing leaves out nothing. The change then supersedes, and nothing warns.
- `ignore` has no effect on HTML. It does on XHTML.

**An `ignore` that is too wide hides real changes.** The pack's author answers for that.
Where the paths leave no value at all, there is nothing to compare, and the digest decides.

Both digests stay on the entry, so `bytes changed, text did not` is what to look for.

### `[search]`

An optional table that gives `source search` an endpoint. Its keys are in [Source packs](cli-reference.md#source-packs).
`source check` refuses a `[search]` whose `scheme` this pack does not declare, or whose `template` is not `http(s)`.
It refuses a `template` with no `{query}` slot, or with a slot other than `{query}` and `{limit}`.
It refuses an empty `items` or `id`.
Each `fixtures` file must be a path inside `fixtures/` and must exist.
It must yield a candidate, and yield only identifiers the scheme's pattern admits.

### `[fixtures]`

Map each identifier to a recorded response under `fixtures/`:

```toml
[fixtures]
"doi:10.1167/tvst.8.5.14" = "crossref-tvst.json"
```

The identifier's scheme must be one this pack declares. Its local id must match that scheme's pattern.
Every file under `fixtures/` must be named here. An unnamed file belongs to no scheme and is an error.
Write each path relative to `fixtures/`, as `crossref.json` and not `./crossref.json`.

For a `listing` or `dcat` scheme, record the page under the identifier without a pin.
`source check` reads it, and the name it picks must resolve.
Record the file itself under the pinned identifier. Only that fixture is extracted.

For a scheme with a `pin`, record what `read` answered under the mutable identifier.
`source check` reads the value from it, and the identifier it pins must resolve.

### `[vendored]`

Never write this table by hand. `yidam-vendor-update` writes it on each copy it makes.
So does the bootstrap's vendor step, for each pack the bootstrap pinned.

| Key | Value |
|---|---|
| `pin` | The `prelude_sources` entry this copy satisfied, verbatim. |
| `from` | The repository it was copied from. |
| `commit` | The commit it was copied at. |

An authored pack that carries `[vendored]` is an error. So is a vendored copy without one.

## Write a transform

A transform is a pure gluon script under `transforms/`. A scheme names at most one of each kind.

| Transform | Entry point | Used by |
|---|---|---|
| `describe` | `Parsed -> EntryDraft` | `source add`, and `source check` over the fixtures. |
| `extract` | `Parsed -> Reading` | `catalog extract`, on an artifact fetched through this scheme. |

The script is a single function value. The host parses the response, and the script never sees bytes.

### What a transform receives

`resolve.media` chooses the parser. JSON, XML and CSV are read, including `+json` and `+xml` types.
Any other media type is refused by name.

The host hands the script a flat list in document order:

```
type Parsed = { media_type : String, fields : Array Field }
type Field  = { parent : Int, name : String, path : String, value : Value }
type Value  = | Text String | Int Int | Number Float | Flag Bool | Empty | Unrepresentable
```

| Format | How it becomes fields |
|---|---|
| JSON | Each object member and array item is a field. An array item's name is its index. The document itself is not a field. |
| XML | Each element is a field. An attribute is a child named `@name`. Text is a child named `#text`. |
| CSV | The first row is the header. Each row is a field named by its index, with a child per column. |

`parent` is the index of the parent field, or `-1` at the root.
`path` joins every name from the root with `/`, such as `message/title/0`.
A container's value is `Empty`. Its children follow it in the list.
A JSON `null` and an empty CSV cell are also `Empty`.
Whitespace between XML elements is dropped. Adjacent XML text joins into one `#text` field.

Select a field by its `path`. JSON object order is not something a transform can rely on.

### What a transform returns

A `describe` returns an `EntryDraft`:

```
{ name : Option String, kind : Option String, date : Option String,
  description : Option String, identifiers : Array { key : String, value : String } }
```

Leave a field `None` when the response does not say. A `None` kind takes the scheme's `type`.
Each `identifiers` key is what a `then` reads as `describe.<key>`.

An `extract` returns a `Reading`:

```
{ media_type : String, text : String }
```

An empty `media_type` or an empty `text` is refused, and no reading is recorded.

This `describe` takes a Crossref title and PMCID:

```
\p ->
    let same : String -> String -> Bool = \a b -> a == b
    let pick name acc f =
        match acc with
        | Some found -> Some found
        | None -> if same f.path name then Some f.value else None
    let text : String -> Option String = \name ->
        match array.foldable.foldl (pick name) None p.fields with
        | Some (Text s) -> Some s
        | _ -> None
    let ids =
        match text "message/pmcid" with
        | Some d -> [{ key = "pmcid", value = d }]
        | None -> []
    { name = text "message/title/0", kind = None, date = None, description = None, identifiers = ids }
```

### The closed prelude

A transform runs in the calculator arm's closed prelude, as a calculator does.
Its modules are already bound by name, so write no `import!`:

| Bound modules |
|---|
| `array`, `bool`, `byte`, `char`, `cmp`, `float`, `foldable`, `function` |
| `int`, `list`, `map`, `option`, `result`, `show`, `string` |

No file, process, environment, network or `debug` module is reachable.
A script that invokes any macro is refused before it runs.
A call budget stops a script that loops.

### Builds without transforms

Transforms need the `source-transforms` feature. The released binary includes it from `cli/v0.38.0`.
An earlier release does not, and neither does a source build that leaves the feature out.
`yidam --version` lists the features a binary was built with.

A build without it still checks the rest of each pack.
It reports one info finding per pack with transforms, saying they were not checked.
`catalog extract` reports an artifact that needs a transform as skipped.

## Check a pack

Run the check after every change to a pack or a pin:

```sh
yidam source check
yidam source check --format json
```

`--format` is `text` (the default) or `json`. It reads only the repository, never the network.

It verifies that:

- each `pack.toml` parses, with no unknown key
- the name matches its directory, the directory is a pack name, and the version is `MAJOR.MINOR.PATCH`
- `entry.md` exists
- the pack declares at least one scheme
- each pattern is anchored and compiles
- each `resolve` is one form, `http(s)`, and every slot is bound
- each `match` is anchored and compiles, and no address carries a `#`
- each `type` is a catalog type
- each transform path is `transforms/<name>.glu` and exists
- each `then` names a declared scheme and reads `describe.<key>` from a scheme that declares a `describe`
- `min_interval` and every `auth` entry are well formed
- every fixture is claimed by a scheme, matches its pattern, and exists
- every recorded listing or catalog picks a name that resolves
- each `pin` binds from `mutable`, writes `{pin}`, and its scheme's pattern has a `pin` group
- every recorded pin read answers a value that pins a resolving identifier
- each `paginate` is one form, and names query parameters, an array path, and how to know the last page
- each `ignore` path has no empty name and is not only `*`, and in XML an `@name` comes last
- a scheme with `ignore` and a `media` answers in XML or JSON
- a `[search]` holds to the rules under [`[search]`](#search)
- no two enabled packs declare one scheme
- every vendored pack has its pin, and every pin has its satisfying copy

It also admits each transform and runs it over its scheme's fixtures.
A build without `source-transforms` skips that part and says so.
Each `then` key must be yielded for at least one fixture.

This list names the kinds of thing the check refuses, not each message. The check is the rule.

The JSON report has `passed`, `packs` and `pack_findings`. Read `passed` rather than counting errors.
Each finding has `severity`, `pack`, `path` and `message`. Any `error` fails the check.

A corpus with no packs and no pins passes. It says so.

### Run it in CI

The scaffolded workflow does not run it. Add a step after the binary is installed:

```yaml
- name: Check source packs
  run: yidam source check
```

It exits nonzero on any error. A release before `cli/v0.38.0` does not check transforms there.

## Readings on an artifact

`catalog extract` records each reading under the artifact it was taken from:

```yaml
artifacts:
  - sha256: 9f2c8e…
    media_type: application/xml
    from: 0
    readings:
      - sha256: 41d0a7…
        media_type: text/plain
        by: scholarly@0.1.0/transforms/europepmc-body.glu@sha256:7be1…
```

| Field | Value |
|---|---|
| `sha256` | The reading's own digest, in the same vault cache as the artifact. |
| `media_type` | What the reading is. A quotation is compared with the first `text/plain` reading of the whole artifact. |
| `member` | The file inside a zip this reading is. Absent for a reading of the whole artifact. |
| `by` | What took it. A transform is `<pack>@<version>/<path>@sha256:<script hash>`. A PDF's is `<crate> <version>`. A zip member's is `unzip`. |

A changed transform script is a new `by`, so `catalog extract` takes a new reading beside the old.
A reading already taken is never replaced.

A location names the bytes fetched, never a member inside them.
So the location for a file inside a zip names the zip, and no pin or template carries a `#`.

### Read a file inside a zip

Name the file under `members:`, beside the location's value:

```yaml
location:
  - kind: url
    value: https://www2.census.gov/census_2010/04-Summary_File_1/Ohio/oh2010.sf1.zip
    members:
      - oh2010.sf1.prd.packinglist.txt
```

Fetch the zip, then run `catalog extract`.
It unpacks each named member into the cache and records it as a reading of the zip:

```yaml
    readings:
      - sha256: 5e07b2…
        media_type: text/plain
        member: oh2010.sf1.prd.packinglist.txt
        by: unzip
```

The member's `sha256` is its own, and its `media_type` comes from its extension.
A member's text is never the zip's text reading.

A member path must stay inside the archive.
Lint refuses `..`, a leading `/`, a drive letter and a backslash.
Lint also reports a member written into the `url` after `#`.
The fragment is never sent, so the fetch takes the whole zip.
`catalog extract` refuses a member over 1 GiB, a zip of more than 10,000 entries, zip64, and encryption.
It reads stored and deflated members, and checks each one's CRC.

An entry written before `readings:` holds its PDF reading under `text:`. It is still read.

Run `yidam vault push` afterwards to share readings with other machines.
See [Reading a PDF](cli-reference.md#reading-a-pdf) for the PDF steps.

## See also

- [Fetching an identifier](cli-reference.md#fetching-an-identifier): what `catalog fetch` does per request.
- [Source packs](cli-reference.md#source-packs): the reference summary.
- [Artifact vaults](artifact-vaults.md): where fetched bytes and readings are kept.
- [RFC-0048](rfcs/0048-source-packs.md): why packs exist, and what is still to come.
