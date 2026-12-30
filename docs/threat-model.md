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
| An agent in your checkout | What you can reach from that shell: every tracked file, git, and `yidam` itself | Yes |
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

**A local `yidam run` executes the corpus's code as you.** A step can read and write what your
account can, and it can reach the network. It is killed at its deadline, with its process group.
That is ten minutes unless the capability declares `deadline_seconds`. The deadline stops a step
that hangs. It does not contain a step that is hostile. For a corpus you did not write, the
answer is [a cluster run](cluster-runs.md). A pod and a network policy contain each step there.
yidam has no local sandbox.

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

## An agent in your checkout

An agent that runs in your shell acts with your rights. This is a common way to work:
[RFC-0078](rfcs/0078-a-declaration-reads-its-review-from-history.md) §8 records a count over 22
derived repositories, all run by one operator. Of 35,097 non-merge commits, 18,240 were not
written by a yidam tool and name a model as co-author.

Such an agent can:

- **Edit any tracked file.** That includes `.yidam/config.toml`, `.yidam/capabilities.toml` and
  `.yidam/sangha/electors.md`. The last is the
  [trust root](rfcs/0012-elector-attestation.md) for the seats' signing keys.
- **Accept a proposal.** `yidam propose accept` checks the drafts against the gate. It does not
  check [who runs it](../yidam/cli/src/cmd/propose/accept.rs).
- **Go around that command.** A plain `git merge` of the proposal branch
  [skips its gate](inside-a-proposal.md).

**So yidam cannot stop an agent approving its own proposal on that machine.** The proposal branch
is a place to review, not a permission. [RFC-0020](rfcs/0020-proposal-surface.md) leaves accepting
to a person at a shell, and an agent in that shell can type the same command.

Nor does a loopback server add a boundary. [RFC-0029](rfcs/0029-write-tier.md) §2.2 says that its
loopback clause reads like one and is not. Any process on the machine can reach the port.

What does hold is held by something else:

| What holds | Who holds it | What it depends on |
|---|---|---|
| A protected branch with required review | The forge | The agent has no login there that can approve or change the rule. yidam does not set the rule up |
| A signing key the agent cannot reach | Whoever keeps the key | Where the agent can reach it, a signature does not show that a person read the bytes ([RFC-0078](rfcs/0078-a-declaration-reads-its-review-from-history.md) §6) |
| The harness's own permissions | The harness | You set them. The [settings yidam installs](../sadhana/root/claude-settings.json) hold two hooks and no permissions, and its [optional guards](cli-reference.md#hooks-around-a-tool-call) catch mistakes, not intent |
| A server started with `--drafts` | The server's operator | The agent has that server and no checkout. The server [holds no git key](cluster-runs.md#land-what-a-server-drafted), so all it can leave is a proposal |

**Every name in history is a declaration.** Whoever makes a commit writes its author line and its
trailers. A `Model` cell in [`electors.md`](../sadhana/sangha/electors.md) is text in a tracked
file. A signature shows who held a key. Under one operator, keys do not tell one seat from another
([RFC-0012](rfcs/0012-elector-attestation.md)).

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
  sizes. The server answers up to 128 calls at once, and each takes a thread. So a busy client
  slows the others. Put a proxy that limits rate in front of a server other people reach.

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

## Protocols yidam implements

For most protocols yidam calls a library. It implements the ones below itself, so no library's
maintainer reads them for it. The last column names what makes a person read the code again.
Files are under `yidam/cli/src/`. Lines are those above the file's tests, comments included.

| Protocol | File | Lines | Fuzz target | Specification | Read again after |
|---|---|---|---|---|---|
| MCP over HTTP: which requests are served | cmd/serve/http.rs | 1,259 | none, [#3195](https://github.com/goedelsoup/yidam/issues/3195) | MCP 2025-06-18, Streamable HTTP. RFC 7235 | A new MCP revision. A bump of `hyper` or `hyper-util` |
| JSON-RPC and the MCP methods | cmd/serve/mod.rs | 1,903 | none, [#3196](https://github.com/goedelsoup/yidam/issues/3196) | JSON-RPC 2.0. MCP 2025-06-18 | A new MCP revision |
| MCP argument check, a part of JSON Schema | cmd/serve/tools.rs | 612 | none, [#3197](https://github.com/goedelsoup/yidam/issues/3197) | JSON Schema 2020-12: `type`, `enum`, `items`, undeclared names | A keyword new to an `inputSchema` in the MCP contract |
| Access tokens and the key set | cmd/serve/oauth.rs | 661 | `bearer_token`, the token only | RFC 7515, 7517, 7519, 6750 and 9728 | An RFC that updates one of these. A bump of `ring` |
| AWS request signing | vault/sigv4.rs | 273 | none, [#3198](https://github.com/goedelsoup/yidam/issues/3198) | AWS Signature Version 4, which has no revision number | A change to AWS's signing rules. A bump of `hmac` or `sha2` |
| LSP framing and methods | cmd/lsp.rs | 1,488 | none, [#3199](https://github.com/goedelsoup/yidam/issues/3199) | LSP 3.17 | A new LSP version |
| Hybrid key exchange, `X25519MLKEM768` | outbound/hybrid.rs | 184 | none, [#3200](https://github.com/goedelsoup/yidam/issues/3200) | RFC 10024. FIPS 203 | A bump of `ml-kem`, `rustls` or `ring` |
| GitHub App token request | cmd/cluster/github_app.rs | 498 | none, [#3201](https://github.com/goedelsoup/yidam/issues/3201) | RFC 7515 and 7519, RS256 only | A change to GitHub's App authentication. A bump of `ring` |

A test fails when a file starts to implement a protocol and has no row here. It also fails when a
file has grown or shrunk by a quarter since its row was written.

**`ml-kem` is pinned to one exact release**, because nobody has audited it. A weekly check fails
when crates.io has a newer one.

**The hybrid key exchange goes when the provider has its own.** yidam uses the `ring` provider of
`rustls`. As of `rustls` 0.23.49 that provider has no post-quantum group, and only the
`aws-lc-rs` provider does.
[RFC-0081](rfcs/0081-outbound-tls-prefers-a-hybrid-key-exchange.md) compares the two.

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

- **Instructions in text an agent reads.** A dependency’s node or a fetched document may contain instructions designed to steer a model.
  The CLI returns that text without filtering or marking it. Treat the text as data.
  Review any changes the agent commits after reading it.
  [An agent in your checkout](#an-agent-in-your-checkout) explains what the agent can do.
- **A false claim.** The gates check that a claim is cited and tagged. They do not check that it
  is true.
- **Another user of your account.** Anything that runs as you can read the corpus, the cache and
  the environment.
