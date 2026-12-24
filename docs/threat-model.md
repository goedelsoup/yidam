# Threat model

*Whose bytes the `yidam` binary reads, what it promises about each, and what it does not.*

yidam is a tool you run on a repository you chose to work in. It also reads things you did not
write: another corpus's bundle, a PDF from a publisher, a request from a client. This page says
which of those it trusts. To report a vulnerability, follow the
[security policy](https://github.com/goedelsoup/yidam/security/policy).

## Actors

| Actor | What they reach | Trusted |
|---|---|---|
| The corpus author | Every file in the repository you run yidam in, its configuration included | Yes |
| The author of a calculator | A process on your machine, started by `yidam run` | Yes |
| The author of a dependency corpus | The nodes, classes and manifest in a bundle or a path dependency | No |
| The publisher of a fetched document | The bytes `catalog fetch` stores and `catalog extract` reads | No |
| A client of `serve --http` | The served tools, over a socket | No |

**The corpus author is trusted.** Running yidam in a repository is like running its build.
Read a repository you do not know before you run `yidam run` in it.

**The author of a calculator can be mistaken, and is assumed not to be hostile.** A shell
calculator runs with your permissions. It gets a fixed set of environment variables, plus those
its declaration names. It starts in a scratch copy of the files it declared. Both catch a
mistake, and neither is a sandbox. [RFC-0042](rfcs/0042-typed-calculator-arm.md) records the
decision.

**The author of a dependency corpus supplies data.** Declaring a dependency, fetched or by path,
does not trust its nodes. yidam never runs a calculator that a dependency declares. These hold
for a hostile bundle:

- No entry is written outside the directory the bundle unpacks into, and no link is created.
- A bundle that claims more than it may hold is refused before any of it is written.
- `serve --bundle` ignores a `config.toml` in a `.yiz`, so one cannot turn on writes. A branch's
  own bundle turns them on only where you also pass `--drafts`.
- The digest in `.yidam/tonpa.lock` is compared before anything is unpacked. A changed bundle is
  refused. The first install has no digest to compare.

**That author also chooses where their nodes link to.** A dependency's `public_base` is the address
the `openai` profile puts in each citation of its nodes. yidam never opens it. `tonpa add` does not
ask about it, and `tonpa.lock` shows it in review.

**The publisher of a document supplies bytes.** Extracting text from one never runs it. A
document the extractor cannot read is reported, and the run goes on to the next entry.

## Clients of the server

`yidam serve --mcp` over stdio has one client: the process that started it. Over HTTP, the
address you bind decides who can ask.

| Bind | Who can reach it | What is promised |
|---|---|---|
| Loopback, the default | Any process on this machine | Reads. Writes too, where the corpus sets `[serve] act` |
| Anything else | Anyone who can reach the port | Reads only. `act` is refused |
| Anything else, with `--drafts` | The same, holding a token your identity provider signed | Reads. A mapped caller may also leave a proposal in the vault. The server holds no git key |

- **No browser page by default.** A request with an `Origin` you did not allow is refused, which
  stops a web page from driving a server on your loopback.
- **A token limits who can read.** It does not name the caller. `--oauth` does.
- **Off loopback with neither, the server warns at startup.** It lists the tools anyone can call.
- **A server that drafts can be made to draft badly.** What it leaves is checked by the lander and
  then read by a person. [Cluster runs](cluster-runs.md#land-what-a-server-drafted) says what a
  compromised one could do.
- **Each request is limited, and the number of requests is not.** [Limits](#limits) has the
  sizes. The server answers one request at a time, so a busy client slows the others. Put a proxy
  that limits rate in front of a server other people reach.

[Connecting an agent](mcp-server.md) covers the setup.

## Parsers

Each parser below reads bytes from an actor this page does not trust. Each has a fuzz target, in
`yidam/cli/fuzz/`, that runs every week. A pull request runs each target over its saved inputs.

| Parser | Whose bytes | Fuzz target |
|---|---|---|
| Bundle reader: gzip, tar and `manifest.yml` | Dependency author | `bundle` |
| Node: YAML, claims, finding records, markers | Dependency author | `node` |
| Class definition, `.ont.yml` | Dependency author | `ontology` |
| Front matter and markdown links | Dependency author | `front_matter` |
| YAML, reading and writing | Dependency author | `yaml` |
| Citation span, looked for in the cited node | Dependency author | `citation_span` |
| Zip archive member | Publisher | `zip_member` |
| Query language and `where` filter | HTTP client | `query` |
| OAuth access token | HTTP client | `bearer_token` |

A parser must return an answer or an error. A crash, a hang or memory without a bound is a
defect.

HTTP framing and JSON are left to `hyper` and `serde_json`.

PDF text has no target. The library that reads it can crash on a hostile PDF, or never finish. So
`catalog extract` runs it in a process of its own, with a time limit. Either failure is reported
as a document that could not be read.

## Limits

| Input | Limit |
|---|---|
| YAML aliases and nesting | Refused past the parser's alias budget, and past 64 levels |
| A bundle, packed or unpacked | 1 GiB, and 100,000 entries |
| A fetched document, as sent and as decoded | 1 GiB, or what `YIDAM_FETCH_MAX_BYTES` says |
| A gzip-encoded response | Also 200 times the bytes sent, or 64 MiB if that is more |
| All the pages of a paged source | A quarter of a document's limit |
| A silent publisher | 5 minutes |
| A zip member | 1 GiB unpacked |
| Reading one PDF | 120 seconds, and 64 MiB of text |
| A request body | 1 MiB, and 30 seconds to arrive |
| Connections to the server | 128 |

Two things have no limit. A publisher that keeps sending slowly can hold `catalog fetch` open. A
PDF can use any amount of memory while it is read, in a process that ends with the reading.

## What yidam does not protect against

- **Instructions in text an agent reads.** A dependency's node or a fetched document can hold text
  written to steer a model. yidam returns it as written, and does not filter or mark it. Treat it
  as data, and review what an agent commits after reading it.
- **A false claim.** The gates check that a claim is cited and tagged. They do not check that it
  is true.
- **Another user of your account.** Anything that runs as you can read the corpus, the cache and
  the environment.
