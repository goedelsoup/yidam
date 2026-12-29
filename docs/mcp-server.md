# Connecting an agent

*How to put a corpus behind an MCP server and point an agent at it. Five minutes.*

`yidam serve --mcp` is the surface that makes a corpus reachable by an agent. That is close to the
point of the whole system. [RFC-0005](rfcs/0005-mcp-tool-contract.md) specifies the tool contract:
the names, the arguments, the response shapes. That is what someone implementing a second server
needs. This is the other document. It covers what to put in a client configuration. It says which
tool to reach for, and how to tell what you are connected to.

---

The [snapshot experiment](inside-a-query.md#three-views-of-one-edit) shows when a running server sees an edit.
[Inside retrieval](inside-retrieval.md) compares `retrieve`, `query` and `pack` on the same two stations.

## 1. Check which binary carries `serve`

**Any of them.** `serve --mcp` is in the default build. The install script, the Homebrew tap, mise
and `cargo binstall` all give you that one. It includes semantic retrieval and needs no C
toolchain. Through mise, that is:

```sh
mise use -g "github:goedelsoup/yidam[version_prefix=cli/v]@latest"
```

`version_prefix` filters this repository's four tag prefixes down to the CLI's. Without it
`@latest` resolves the editor release, which ships only a `.vsix` — so it fails rather than
installing something stale. See [installation](installation.md#mise).

The `vector-read` feature is in the default set. What it adds is not the server but the
*quality of one tool*. With it,
`retrieve` fuses semantic search over a vector index with keyword search. Without it, `retrieve` falls back to
keyword search and says so on every call. `get_node`, `neighbors`, `list_nodes`,
`open_questions` and every resource are identical in both builds.

```sh
yidam --version
# 0.2.1 (a1b2c3d) [reports tonpa]          ← serves; retrieve is keyword
# 0.2.1 (a1b2c3d) [reports vector-read index tonpa]    ← serves; retrieve is semantic
```

A binary from before `vector-read` joined the default set prints the first form; reinstalling
from any channel gives the second. On an Intel Mac, semantic retrieval also needs ONNX Runtime
installed (`brew install onnxruntime`) — see [Installation](installation.md#check-which-build-you-have).

Inside a yidam checkout, `mise install && mise run yidam-build` provisions the toolchain and
installs a `--features full` binary into `.local/bin`.

> Worth knowing what the fallback is, because it is not a stub. Keyword retrieval spans
> installed dependencies, labels each result with its `origin`, and qualifies foreign ids,
> as the vector path does. See §4. It is lexical rather than semantic, and that is the whole
> of the difference.

---

## 2. Configure the client

### Claude Desktop, as a bundle

The one route with no terminal in it. Download the `.mcpb` for your machine from the [latest CLI
release](https://github.com/goedelsoup/yidam/releases) . Drag it onto Claude Desktop's
Extensions pane. On a Mac you can use a shell instead:

```sh
open yidam-0.37.0-aarch64-apple-darwin.mcpb    # Apple silicon
open yidam-0.37.0-x86_64-apple-darwin.mcpb     # Intel
```

An `.mcpb` is a zip holding a manifest and the `yidam` binary. The bundle installs nothing onto
your `PATH` and writes no configuration file by hand. **The installer asks which corpus to
serve**: a directory picker fills `--root`, replacing the `cd` incantation two sections below.
That question is the whole reason this channel exists. It is the one thing every other route
leaves to the working directory.

Two things to know. The Mac bundles carry the **default build**, so `retrieve` is semantic once
the corpus has an index (§1). On an Intel Mac that also needs `brew install onnxruntime`.
Without it, `retrieve` over an index answers with an error that says so. The **Windows** bundle, new in `cli/v0.36.0`, carries the
[keyword build](installation.md#windows), so its `retrieve` matches words only. A Linux user wants one of
the routes below.

The version is the CLI's own: `yidam-0.37.0-…` carries `yidam 0.37.0`. A bundle installed six
months ago runs a binary these docs may no longer describe. Reinstalling is dragging a newer
file onto the same pane.

### Claude Code, as a plugin

This is the one that gives you both halves. Four of the seventeen read tools the contract
freezes exist for one reason. The practice is documented in the prelude. But *an agent that has
to hold that prose in context complies by having remembered*. The plugin puts the prose and the
tools in the same install.

```
/plugin marketplace add goedelsoup/yidam
/plugin install yidam@yidam
```

What arrives: the MCP server, registered, plus thirteen skills. Each fires at the point a
decision is made. `writing-a-corpus-commit` fires before a commit subject and
`tagging-a-claim` before an evidence tag. `linking-a-node` fires before a link,
`citing-a-dependency` before a `cites:`. `reading-a-corpus` fires before answering from the
corpus rather than the model. `answering-from-a-corpus` fires before an answer is sent
to somebody outside the corpus. `starting-a-session` fires at the start of a session, where
what to do next is the decision. `running-a-round` fires when the work is the loop itself. It
takes the first act a tool can take, verifies it, records it, and repeats. `starting-a-corpus` fires where there is no corpus yet. It
calls no tool, because there is no server to call. Four more call none, because the server has no act for them. `revising-a-class` fires when a class no longer fits its instances. `upgrading-a-corpus` fires on a re-vendor or a migration. `resolving-in-a-sangha` fires when electors disagree. `storing-an-artifact` fires when bytes are too large or too licensed for git. They run the CLI. Each of the others names
the tool, and points at the prelude for the reasoning. None restates a rule: a second copy of
a closed vocabulary is a second thing to hold in step. About 1,200 tokens are always on; the
rest is paid only when a skill fires.

**The plugin comes from the latest CLI release.** Claude Code reads the marketplace from this
repository's default branch, and the marketplace points at the last release. A binary older than
that release can lack something a skill names, and then the repair is to upgrade `yidam`.
[Which copy of a skill to follow](../yidam/plugin/README.md#which-copy-of-a-skill-is-authoritative)
covers the rest.

The same folder installs into [Antigravity](#antigravity) and [Codex](#codex).
[The plugin's README](../yidam/plugin/README.md) says what differs there.

**It also changes Claude Code itself.** `/yidam-review` opens a pane that reads a corpus
branch from yidam's own reports. It lists the commits in a range, and the nodes and edges the
range changes. It shows what `graph-check`, `lint` and `regen --check` say, as CI will. The
advisory reports follow, `check-diff` and `score`, and neither gates. Claude can ask for the
same review through the `review_range` tool. A row above the prompt carries the loop, read
from `yidam cycle`. Every verdict is the CLI's, and the plugin only arranges the reports. It
runs read-only commands and writes nothing.

**The plugin carries no binary.** Install `yidam` first — any channel in
[installation](installation.md) — and the plugin's launcher will find it. If it cannot, it
prints the install line rather than failing as a dead server. If `yidam` lives off `PATH`, set
`YIDAM_BIN` to it.

**One corpus can be served to every project.** Set [`YIDAM_ROOT`](configuration.md#corpus-and-runtime) to it, in your shell or in Claude
Code's settings `env`. The launcher then serves that corpus wherever a session opens. A
subdirectory of a corpus serves that corpus, as it does for `yidam status`. The launcher
refuses, naming the variable, if no `.yidam/` is at or above it. Without the variable it serves
the project's git toplevel. The rest of the environment reaches the server unchanged, so
`FASTEMBED_CACHE_DIR` and the `HF_*` variables need nothing more. The model cache follows the
corpus root by default.

**A project can be served fewer tools.** Set `YIDAM_SERVE_TOOLS` for it, such as
`retrieve,get_node,open_questions`. The launcher passes it as [`--tools`](#serving-fewer-tools).
The server reads it too, from cli/v0.34.0 on. A binary of either age serves the short list.

**It refuses to serve a directory that is not a corpus.** A plugin is installed once, and
Claude Code starts its servers in every project you open. `serve` refuses a directory with no
`.yidam/`. It says which variable named the directory when `YIDAM_ROOT` did. Every client gets the
same refusal. The launcher only finds the binary.

**The refusal now names a repair that works.** It used to offer `yidam clone` and `yidam
overlay`. Both derive from the checkout the shell is standing in. Neither did anything in the
project the message was printed for. The server's refusal names `yidam init`.
That writes the smallest corpus where the shell is standing.
The plugin's `starting-a-corpus` skill decides the classes in a conversation first. The refusal does not name it.
[first-corpus-by-hand.md](first-corpus-by-hand.md) covers doing it without an agent.

`bootstrap.md` does not travel. It is the prelude skill for an *empty* repository. Loading it
into a corpus that already exists is wrong, and that is what the plugin installs into.
`starting-a-corpus` is not a copy of it. It asks the ontology questions and writes the
smallest corpus that passes the gates. Then it hands off to the dialogue for the growing.

### Claude Code, by hand

Run this from inside the corpus repository:

```sh
claude mcp add yidam -- yidam serve --mcp
```

`--scope project` writes it to `.mcp.json` in the repository instead of your local settings.
The server then becomes part of what a collaborator checks out, rather than something each of
them rediscovers. You get the server and none of the skills.

### Any client that takes an `mcpServers` block

```json
{
  "mcpServers": {
    "yidam": {
      "command": "yidam",
      "args": ["serve", "--mcp"]
    }
  }
}
```

Transport is stdio. The server reads newline-delimited JSON-RPC on stdin and writes frames to
stdout. **The startup banner and every warning go to stderr.** A client that merges the two
streams corrupts the protocol.

### Configuring other clients

These snippets were written from each client's documentation. They were not tested with those clients.
Each snippet starts the same `yidam serve --mcp` over stdio and gives the client the same tools. The
server refuses a directory that is not a corpus. It names `YIDAM_ROOT` when that pointed it there.
It reads `YIDAM_SERVE_TOOLS`. A client configured by hand therefore gets what the plugin's launcher
gives. The launcher also passes the variable as `--tools`.
A released binary older than the variable reads that. To serve one shared corpus to every project, add `YIDAM_ROOT` to the entry's `env`.
What none of them gets is the install line. A client whose entry names a `yidam` that is not on
`PATH` reports a server that failed to start. The launcher turns that into
[installation](installation.md). Use an absolute `command` if the client's `PATH` is not your shell's.

**Cursor**: `.cursor/mcp.json` in the project, or `~/.cursor/mcp.json` for every project.

```json
{
  "mcpServers": {
    "yidam": {
      "command": "yidam",
      "args": ["serve", "--mcp"]
    }
  }
}
```

**VS Code and GitHub Copilot**: `.vscode/mcp.json` in the workspace. The top-level key is `servers`,
not `mcpServers`, and `type` is named.

```json
{
  "servers": {
    "yidam": {
      "type": "stdio",
      "command": "yidam",
      "args": ["serve", "--mcp"]
    }
  }
}
```

VS Code's newer Copilot configuration reads an `mcpServers` block from `.mcp.json` at the workspace
root. It takes the same `type`, `command` and `args`. Its documentation marks `.vscode/mcp.json` as
the older destination, so check which one your VS Code version offers.

**Codex**: `.codex/config.toml` in the project, or `~/.codex/config.toml` for every project. The
table is `mcp_servers`, with an underscore. In a derived repository, ask for it rather than typing
it. [Codex](#codex) says what it writes.

```bash
yidam migrate scaffold --entry codex-mcp
```

**Antigravity**: `.agents/mcp_config.json` in the project, or `~/.gemini/config/mcp_config.json`
for every project. [Antigravity](#antigravity) has the entry and what to set in it.

**Gemini CLI**: `.gemini/settings.json` in the project, or `~/.gemini/settings.json`.

```json
{
  "mcpServers": {
    "yidam": {
      "command": "yidam",
      "args": ["serve", "--mcp"]
    }
  }
}
```

`gemini mcp add yidam yidam serve --mcp` writes the same entry. Its `cwd` key names the directory the
server starts in; see [the working directory](#the-working-directory-is-load-bearing).

### Codex

`yidam migrate scaffold --entry codex-mcp` writes `.codex/config.toml`. Nothing writes it unless
you ask, and nothing touches `~/.codex/config.toml`.

```toml
[mcp_servers.yidam]
command = "sh"
args = ["-c", 'root=$(git rev-parse --show-toplevel 2>/dev/null || pwd); PATH="$root/.yidam/bin:$PATH:$root/.local/bin"; exec "${YIDAM_BIN:-yidam}" serve --mcp']
env_vars = ["YIDAM_ROOT", "YIDAM_BIN", "YIDAM_SERVE_TOOLS"]
```

The command names no directory, so it survives a move and can be committed. It takes the binary
from `YIDAM_BIN`, else `.yidam/bin/`, else `PATH`, else `.local/bin/`. `env_vars` hands the server
the three variables from your shell. It runs `sh`, and it has not been tried on Windows.

A file of your own is not edited. The command prints the table to add, or to replace a bare
`yidam` with. `yidam doctor` warns about a bare one where the repository holds a pin.

**Trust the project.** Codex reads a project's `.codex/config.toml` only once you do. `codex mcp
list` shows whether `yidam` is configured, and `/mcp` shows it inside a session. Check both if you
also have a `yidam` entry in `~/.codex/config.toml`. `codex mcp add yidam -- yidam serve --mcp`
writes the bare form, which skips the pin.

**Check what it serves.** The [banner](#4-check-what-you-are-connected-to) names the binary and the
corpus. From a shell in the project, this prints it and exits:

```bash
.yidam/bin/yidam serve --mcp </dev/null
```

**A linked worktree has no pin of its own** until you run `mise run worktree-setup` there. Until
then it serves the worktree's corpus with the `yidam` on `PATH`. See
[Working in a Codex worktree](cli-reference.md#working-in-a-codex-worktree).

**Fewer tools.** Set [`[serve] tools`](configuration.md#serve-tools) in the corpus, or export
`YIDAM_SERVE_TOOLS`. Codex can also filter on its side, with `enabled_tools` in the table.

**One shared corpus.** Export `YIDAM_ROOT`, or add `env = { YIDAM_ROOT = "/path" }` to the table.

**Local or HTTP.** The table above starts a local server for the folder you work in. To reach a
[server over HTTP](#over-http-for-a-client-that-cannot-spawn-a-process), give the table
`url` instead of `command`, and `bearer_token_env_var` for a token. That server answers for the
corpus it was started on, whatever folder you are in.

**Your corpus's own skills.** The server offers each as a prompt. To list the built ones among
Codex's skills too, see
[Built skills in an agent's own list](cli-reference.md#built-skills-in-an-agents-own-list).

**After editing files, reconnect.** The server answers from what it
[read at startup](#3-choose-the-right-tool). Quit Codex and start it again, or restart the app or
the IDE extension.

### Antigravity

This section is written from Antigravity's documentation. No live Antigravity has run it.

**The plugin may be enough.** It registers the server and installs the skills.
[Install it](../yidam/plugin/README.md#antigravity) to get both. Write the entry below for a
server of your own instead.

```json
{
  "mcpServers": {
    "yidam": {
      "command": "yidam",
      "args": ["serve", "--mcp"]
    }
  }
}
```

No `yidam migrate scaffold` entry writes this file. This entry runs the `yidam` on `PATH`, not a
repository's pin in `.yidam/bin/`. The `antigravity-hooks` entry wires the session brief, not the server.

**Share it through `.agents/`.** Commit `.agents/mcp_config.json`, and everyone who opens the
repository gets the server. Antigravity blocks a repository's MCP servers until you trust the
workspace.

**Name the corpus if the server refuses the directory.** Antigravity does not document which
directory it starts a server in. Add `"env": { "YIDAM_ROOT": "/path/to/your/corpus" }` to the
entry. Antigravity documents no `${workspaceFolder}` expansion for this file. An absolute path is
yours alone, so keep that entry in the file under your home directory.

**Fewer tools.** Set [`[serve] tools`](configuration.md#serve-tools) in the corpus, or
`YIDAM_SERVE_TOOLS` in the entry's `env`. Antigravity can also filter on its side, with
`enabledTools` or `disabledTools` in the entry.

**Beside the plugin.** Antigravity names a plugin's server `yidam_yidam`. A server of your own
named `yidam` therefore does not replace it, as it does in Codex. Disable the one you do not want.

**After editing files, reconnect.** The server answers from what it
[read at startup](#3-choose-the-right-tool). Restart the server or Antigravity.

### The working directory is load-bearing

`serve` locates the corpus with `git rev-parse --show-toplevel`, from wherever the process was
started. It falls back to the current directory when that fails.

**It now refuses to serve a directory that is not a corpus.** Started somewhere with no
`.yidam/`, it fails at the command and names the repair. On the HTTP transport it fails before
the socket is bound. It does not start.

That is a change, and worth knowing if you are upgrading. A client configuration pointing at the
wrong directory used to produce a server that answered every tool with nothing. It now produces a
server that does not come up. The second is the same misconfiguration, reported. The first was
worse than it sounds. Its handshake matched a real corpus that was merely empty. It showed the
same `nodes: 0`, and a `domain` field derived from the directory's own name. An agent had no way
to know a folder was answering it.

A repository bootstrapped an hour ago with nothing written into it yet is still served. The
test is `.yidam/`, not corpus content.

The entries above are correct for a client that starts its servers in the project
directory. For one that does not, or when you are unsure, **say which corpus you mean**:

```json
{
  "mcpServers": {
    "yidam": {
      "command": "yidam",
      "args": ["serve", "--mcp", "--root", "/abs/path/to/my-corpus"]
    }
  }
}
```

`--root` takes the corpus directory, or any directory inside one. The nearest `.yidam/` at or
above it wins — the same corpus `cd`-ing there would have found. This is not `git rev-parse
--show-toplevel`, and the difference matters for a corpus inside another repository. Pointed at
one of those, toplevel resolution answers with the *outer* repository, which is no corpus at
all.

**A `--root` that names no corpus is refused, like a working directory that is not one.** A
typo, or a path that moved, fails at startup. It is not served empty. Every other command that
takes `--root` refuses the same way.

This replaces the shell form these docs used to prescribe:

```json
{"command": "sh", "args": ["-c", "cd /abs/path/to/my-corpus && exec yidam serve --mcp"]}
```

That still works and there is no reason to keep it. It needed an absolute path *and* `exec`.
The `exec` made signals reach the server rather than the shell. That detail has no bearing on
corpora, and a reader had to get it right anyway.

The [plugin](#claude-code-as-a-plugin) resolves the directory for you and checks before it spawns.
The [Claude Desktop bundle](#claude-desktop-as-a-bundle) asks at install time.

### In a git worktree

`.yidam/index/` is gitignored, so a `git worktree add` checkout starts without one. Served
from there, the server looks for an index in this order:

1. The worktree's own `.yidam/index/`. It always wins.
2. The main worktree's index, if it was built at this branch's HEAD or an ancestor of it.
3. Nothing. `retrieve` answers by keyword under `no_index`.

An index built at an ancestor is read with `stale: true`. Its rows name nodes this branch
inherited, and some may have changed since.

An index built on a commit this branch does not contain is refused. Its rows could name nodes
this branch never held. This happens when the baseline moves on and the main checkout rebuilds.
Merge the baseline into the branch, or run `yidam index build` in the worktree. `yidam doctor`
names the refused commit.

`index_source` says which index answered, in the handshake and on every `retrieve`. The banner
prints it too, with the path. `export`, `bundle` and `index push` package only a worktree's own
index.

### Over HTTP, for a client that cannot spawn a process

Every configuration above spawns `yidam` as a subprocess. A client can only do that on a machine
it is running on. A hosted assistant reached through a browser cannot, and neither can the OpenAI
Responses API: they take a URL.

```sh
yidam serve --mcp --http                       # http://127.0.0.1:8787/mcp
yidam serve --mcp --http --port 0              # any free port; the banner says which
yidam serve --mcp --http --bind 0.0.0.0 --port 8080
```

One endpoint, `POST /mcp`, carrying one JSON-RPC message per request. It answers with a single
JSON object; a notification gets `202` and no body. A body past 1 MiB gets `413`. `GET` returns `405`. This server sends no
messages a client did not ask for, so it opens no event stream. The MCP spec allows that in as
many words.

**What to rely on is in the contract.** The `transport` section of
[`tools.json`](../yidam/sdks/parity/mcp/tools.json) lists every path, its methods, its statuses and
its refusal codes. Changing one moves the contract version. A refusal's body is a code, a colon and
some words, such as `body-too-large: …`. Match the code. The words are for a person and may change.
Response headers are not part of it.

The [threat model](threat-model.md#clients-of-the-server) says what each bind promises.

**It is the same server.** The same code the stdio transport calls produces the tools, the
capability block, and the `absence` and `degraded` fields. Only the framing differs.

**One corpus, the tiers the server declares, and by default it authenticates nobody.** The `act`
tier needs [more than a declaration](#two-tools-that-write-and-one-that-does-not-behind-a-declaration):
a loopback bind, or `--drafts`, is among the conditions. The defaults reflect that:

| | |
|---|---|
| `--bind` | `127.0.0.1`. A server on `0.0.0.0` is reachable by anything on the network, and this one asks no one who they are. Any address off loopback prints a warning at startup, naming every tool it exposes. It takes an IP address, not a name: `::1` and `::` work, and `localhost` is refused. |
| [`YIDAM_SERVE_TOKEN`](configuration.md#corpus-and-runtime) or `--token-file` | Unset. Set one, and every request must carry `Authorization: Bearer <token>`. |
| `--allow-origin` | Empty. A request carrying an `Origin` header is refused unless you name it; one carrying none — `curl`, and every server-to-server client — passes. |

**A corpus that declares a private path is not served to other machines.** With a path in
`.yidam/private-paths` that covers what the server reads, any address off loopback is refused at
startup. So is `--oauth`, on any address. A token does not lift either refusal. See
[Two audiences are two repositories](sharing-derivations.md#two-audiences-are-two-repositories).

The `Origin` rule is the MCP spec's defence against DNS rebinding. That is where a page on some
other site drives a server bound to your loopback. A browser always sends the header. Naming the
origins that may reach it is what makes the check mean something:

```sh
yidam serve --mcp --http --allow-origin https://chat.example
```

### A bearer token

To require a token, generate one and give it to the server:

```sh
openssl rand -hex 32 > ~/.yidam-token
yidam serve --mcp --http --bind 0.0.0.0 --token-file ~/.yidam-token
# or: YIDAM_SERVE_TOKEN="$(cat ~/.yidam-token)" yidam serve --mcp --http --bind 0.0.0.0
```

A request without the token gets `401` and `WWW-Authenticate: Bearer realm="yidam"`, on every
path. The check runs after `Origin` and before everything else, so the caller learns nothing about
the endpoint. The banner says `auth: bearer token required` and never prints the token.

There is no flag that takes the token itself. Argv shows in `ps` and in shell history. Set the
variable or the file, not both: the server refuses to start with two. An empty token is refused
too. It does not mean "no token".

Give the client the same header:

- **Claude Code:** `claude mcp add --transport http yidam https://host/mcp --header "Authorization: Bearer $TOKEN"`.
- **The OpenAI Responses API:** the `mcp` tool's `headers` map.
- **claude.ai:** a custom connector's request headers. That option is a beta, and not every
  organization has it.

**What a token does not do:**

- **It names nobody.** Every caller shares one secret, so it cannot supply the author a write
  needs. `[serve] act` stays refused off loopback with a token set. `--oauth` names each caller,
  and [`--drafts`](#drafting-for-callers-on-other-machines) needs it.
- **It does not encrypt.** The token crosses the network in the clear unless something in
  front of the server terminates TLS. Put one there. A token on any address off loopback prints a
  warning at startup that says so.
- **It does not reach a browser.** A browser sends a preflight `OPTIONS` before an
  `Authorization` header, and this server answers `OPTIONS` with `405`.
- **It serves no OAuth metadata.** A client that probes `/.well-known/oauth-protected-resource`
  gets `401`. It should then use the header it was configured with.

### Behind an identity provider

A shared token says who may connect. It never says who is asking. An identity provider can.
With `--oauth`, the server accepts the provider's access tokens and verifies each one.

yidam is the resource server only. It never issues a token, and it holds no credential.
Your provider, or a gateway in front of it, issues the tokens.

Describe the provider in a TOML file:

```toml
# oauth.toml
resource = "https://corpus.example/mcp"          # this server's URL, and the token's `aud`
authorization_servers = ["https://idp.example"]  # published to clients
issuer = "https://idp.example"                   # the token's `iss`
jwks_uri = "https://idp.example/.well-known/jwks.json"
# algorithms = ["RS256", "ES256"]                # the default
# scopes_supported = ["corpus.read"]             # published, not enforced
# leeway_secs = 60                               # clock skew allowed on `exp` and `nbf`
```

`scopes_supported` is [experimental](cli-reference.md#stability). A minor release may change or
remove it, with an upgrade note. The other keys are stable.

```sh
yidam serve --mcp --http --bind 0.0.0.0 --oauth oauth.toml
```

The file lives outside the corpus. A bundle carries its corpus, not its deployer's provider.

**At startup** the server fetches the key set at `jwks_uri`. It follows a redirect only on the same
scheme, host and port. If the fetch fails, it refuses to start. The banner says `auth: OAuth access token for <resource> from <issuer>`. `--oauth` beside
`YIDAM_SERVE_TOKEN` or `--token-file` is refused too. One way in, never two.

**On every request** the token must be a JWT signed by a key in that set. Its `iss` must match
`issuer`. One `aud` must equal `resource` exactly. It needs a future `exp` and a non-empty `sub`.
A token with a `crit` header is refused, because the server understands no JWS extension.
A token minted for another server is refused, even from the same provider. An unknown `kid`
re-fetches the key set, at most once a minute. If that fails, the server says so on stderr and keeps
the keys it holds. It does the same if the new set has no signing key for `algorithms`.

**A withdrawn key** is accepted until the server next fetches the key set. So a set also has a
maximum age. The next request with a token fetches it again once it is older. The age is the
`max-age` in the key set's `Cache-Control`, and never more than an hour. It is an hour where none is
stated. It is never less than a minute, even for `no-store`.

If that fetch fails, the server keeps using the keys it holds. It tries again a minute later at the
soonest. Each time, stderr says `serving on a stale key set`, and how old the set is. To drop a key
at once, restart the server.

**Discovery.** `GET /.well-known/oauth-protected-resource` answers without a token. It is the
RFC 9728 document: `resource`, `authorization_servers`, and the signing algorithms. A `401` points
at it:

```text
WWW-Authenticate: Bearer resource_metadata="https://corpus.example/.well-known/oauth-protected-resource"
```

A rejected token adds `error="invalid_token"`. The reason goes to the server's stderr, never to
the caller.

**Who is writing.** A verified `sub` is a person, so it can become an author. Map subjects to
committers in `.yidam/config.toml`:

```toml
[serve.oauth.authors]
"00u1a2b3c4" = "Ada Lovelace <ada@example.com>"
```

The map is configured, never read from a token's `email` claim. A provider controls its claims;
the corpus controls who commits to it.

The mapping alone writes nothing. A remote author also needs a write path, which is `--drafts`.
Without it `[serve] act` stays refused off loopback, and the refusal names what is missing.

**Declined, on purpose:**

- **yidam as an authorization server.** It would hold credentials and mint tokens. Your provider
  already does both.
- **Static headers per caller.** A list of shared secrets is still shared secrets. It names no one.

### Drafting for callers on other machines

A server off loopback may offer `propose` without holding a git key. It drafts, and something
else lands the draft:

```sh
yidam serve --mcp --http --bind 0.0.0.0 --oauth oauth.toml --drafts \
  --bundle sha256:<digest> --vault-url file:///var/yidam/vault
```

`--drafts` needs all of these, and the server refuses to start without them:

- **`--oauth`**, because each draft needs a person. A bearer token names nobody.
- **`--vault-url`**, because the draft waits there.
- **`[serve] act`** in the corpus's own config, as everywhere. `--drafts` does not declare it.
- **At least one subject in `[serve.oauth.authors]`**. Under `act = "when-identity"` an empty map
  withholds the tier and says so.
- **History.** The corpus is a checkout, or a digest `yidam cluster pin` printed. A `.yiz` holds
  no commits, so there is nothing to draft onto.

A caller whose subject is not mapped can read, and `propose` refuses it. The server's own git
identity is never used.

**The answer says the proposal has not landed.** `written` is null, and `draft` is new:

```json
{ "id": "3f9c…", "state": "waiting", "branch": null, "commit": null, "reason": null,
  "note": "Drafted, and not landed yet. No branch exists…" }
```

**To learn what became of it**, call `propose` again with that id. It drafts nothing:

```json
{ "name": "propose", "arguments": { "draft": "3f9c…" } }
```

`state` is then `landed`, with the branch and its last commit, or `refused`, with the reason, or
still `waiting`. An id the server has never seen also reads `waiting`, so keep the id. Calling
with no arguments again answers for your draft at the same commit and leaves no second one. A
restarted server has forgotten which draft was yours. It drafts again, and the lander refuses
the copy.

**`doubt` is not served here.** It writes a reader's own words, and the lander can only check what
the corpus itself says. Run a local server to record one. `cycle` is served.

**A declared dependency has to be installed.** Without it, every citation into it would look
broken, and the server would draft about that. `propose` refuses and names the dependency. A
digest carries no dependency, so a corpus that has one is served from a checkout.

[Cluster runs](cluster-runs.md#land-what-a-server-drafted) has the sweep that lands drafts, the
permissions, and what a compromised server could do.

### Two probes

`GET /healthz` and `GET /readyz` answer without a token and without an `Origin` check. An
orchestrator's probe carries neither. So neither reads anything from the corpus:

| | |
|---|---|
| `/healthz` | `200 live` once the port is bound. That is before the corpus is loaded. |
| `/readyz` | `503` until the corpus is loaded, then `200 ready`. It is `503` again if the graph stops answering, and once the server is [told to stop](#stopping). |

The server binds first and loads second. A large corpus takes a while to load, and `/mcp` answers
`503` until it is done. A `POST` to either probe path is an ordinary request, checked like `/mcp`.

Both paths and their statuses are in the contract's `transport` section, so a manifest may rely on
them.

Both probes answer while tool calls run.

### Finding a running server

A server on loopback announces itself to the other programs you run. `yidam serve --list` prints
the servers that are up:

```bash
yidam serve --list
yidam serve --list --format json
```

**What is written.** One JSON file for each running server, named `<instance>.json`. The server
writes it once the corpus has loaded, just before it prints its address. It removes the file when
it is told to stop.

```json
{
  "format": 1,
  "instance": "5f0c2b9e7a414d0c9d3e6a1b8c2f7e55",
  "pid": 41873,
  "started": "2026-12-28T14:03:11Z",
  "endpoint": "http://127.0.0.1:8787/mcp",
  "bind": "127.0.0.1",
  "port": 8787,
  "auth": "none",
  "version": "0.37.0",
  "contract": "0.68.0",
  "corpora": [
    { "root": "/Users/ada/corpora/cloud-inventory", "domain": "cloud inventory", "bundle": null }
  ]
}
```

`auth` is `none`, `token` or `oauth`. The file never holds a token, a digest of one, or the path
of `--token-file`. Under `--bundle`, `root` is null and `bundle` holds what the flag was given.
The commit and the node count are left out, because a reload changes them. Read those from the
handshake.

**Where.** In a directory that belongs to you, outside every checkout:

| Platform | Directory |
|---|---|
| Linux | `$XDG_RUNTIME_DIR/yidam/serve`, else `$XDG_STATE_HOME/yidam/serve`, else `~/.local/state/yidam/serve` |
| macOS | `~/Library/Application Support/yidam/serve` |
| Windows | `%LOCALAPPDATA%\yidam\serve` |

`YIDAM_ANNOUNCE_DIR` names another directory. On Linux and macOS the directory has mode `700` and
each file `600`. The server and `--list` both refuse a directory that another user can enter. On
Windows nothing is set or checked: your profile directory's own access list keeps others out.

**How to turn it off.** Each row outranks the rows below it:

| Setting | Effect |
|---|---|
| `--no-announce` | This server does not announce |
| `--announce` | This server announces, whatever its bind |
| `YIDAM_SERVE_ANNOUNCE=0` | No server you start announces. `1` makes every one announce |
| `[serve] announce = false` | No server of this corpus announces. `true` makes every one announce |
| none of them | A loopback bind announces. Any other bind does not |

A server that does not announce writes nothing and answers as it always has. A server that cannot
write its file says why on stderr and serves anyway. Only `--http` servers announce. A stdio
server has no endpoint, so `serve --mcp` and `serve --lsp` never do.

**What a reader may rely on.** A killed server leaves its file behind. So `--list` asks each
announced address for `/healthz` before it reports anything. A server that announces answers with
a `Yidam-Instance` header that holds its `instance`.

| `state` | What `--list` saw | What it does |
|---|---|---|
| `running` | An answer that names the file's instance | Lists it under `servers` |
| `stale` | A refused connection, or an answer that names another instance or none | Lists it under `not_running` and removes the file |
| `unanswered` | No answer within two seconds | Lists it under `not_running` and leaves the file |
| `unread` | A file with a newer `format`, or one it cannot parse | Lists its `path` under `not_running` and leaves it |

`--format json` is a report like any other, in the same envelope. It adds `directory`, `servers`
and `not_running`. Each entry holds the file's keys and a `state`. A program that wants running
servers reads `servers` and nothing else. The envelope's `root` is where the command stood, and
is not a served corpus. The pid is reported and never used as proof, since another process can
reuse it.

Use the command, and not the files, from a program. A program that reads the directory itself has
to make the same checks. The flags, the key and both variables are `experimental`. The
report's fields are in `report.schema.json` for `serve`, and change as that contract does. [RFC-0104](rfcs/0104-a-running-server-announces-itself.md)
has the design.

### Calls at once

`serve --http` answers each connection's call beside the others. It holds at most 128
connections, so that is the most calls it answers at once. A call that waits on a remote service
holds up no other call. A `get_node` is answered while a `propose` waits on a vault, or a
`retrieve` on an index, that never answers.

Every call answers from one snapshot of the corpus, from its start to its end. `propose` and
`doubt` are the calls that write. They take turns: one runs at a time, in the order they arrived.
A write that made a branch reads the corpus again, and puts the new snapshot in place before it
answers.

| A read that | answers from |
|---|---|
| is in progress when a write finishes | the corpus as it was before the write |
| arrives while a write runs | the corpus as it was before the write, without waiting |
| arrives after the write was answered | the corpus as it is after the write |

No read answers from part of each. So a caller that waits for its `propose` to answer reads what
it wrote. A caller that sends a read beside its own `propose` may get the corpus from before it.

Three things still wait:

- **A write behind a write.** A `propose` on a server started with `--drafts` reaches the vault.
  If the vault never answers, the call fails after up to 122 seconds. The writes behind it wait
  that long.
- **A search behind the first search.** Searches share one embedding model, which the first
  `retrieve` loads. Over `[index.remote]` that call also fetches the index's witness, for up to
  about 30 seconds. Other searches wait for it, and then embed one at a time.
- **The server's memory.** Two snapshots are held from a write until the last read of the old one
  ends.

The stdio server reads one line and answers it before it reads the next, as before.

### Stopping

`serve --http` stops on `SIGTERM` or `SIGINT`. It finishes the calls in progress first:

1. It takes no new call. `/readyz` and a new request to `/mcp` answer `503 stopping`.
2. `/healthz` still answers `200 live`, and the port stays open, so a caller is told why.
3. Each call in progress is answered, and its connection then closes.
4. The process exits 0.

| | Limit |
|---|---|
| The calls in progress | 130 seconds |
| Their answers, to be written | 2 seconds more |

A server with nothing in progress exits at once. After 130 seconds it exits anyway, still with 0,
and says on stderr how many calls it cut off. A second signal ends the wait at once. A call that
is cut off may already have written its branch or left its draft.

The limit is longer than a call waits on a remote that never answers. A first `retrieve`
over `[index.remote]` waits 61 seconds. A `propose` that leaves a draft in S3 waits 122. Each of
those then answers with an error. So a call that is cut off is one still moving bytes, such as a
large upload.

Whatever runs the server must wait longer than 132 seconds before it kills the process. The
[cluster component](cluster-runs.md) sets `terminationGracePeriodSeconds: 150`. Kubernetes' default
is 30, which would cut off most calls that reach a remote. Under `docker stop`, pass `--time 150`.

The stdio server handles no signal. It stops when its client closes stdin, or at once on a signal.

### Its stderr, and who reads it

`serve --http` writes its diagnostics to stderr. It never waits for someone to read them. A
supervisor may read the port from the startup lines and then stop reading.

The server holds up to 64 KiB of lines for a reader that is behind. A line that does not fit is
dropped. One line longer than 32 KiB is cut short, and says so. Once the reader is back, one line says how many are missing, in the place where they were:

```text
yidam: 4661 line(s) were dropped here, because stderr did not take them in time
```

If you see that line, read stderr all the time, or send it to a file. A client can cause a line
with no token, so an unread pipe can be filled from outside.

ONNX Runtime embeds a query, and has log lines of its own. They go the same way, and start with
`onnxruntime:`. It says only errors, unless `ORT_LOG` asks for more.

A server that ends with an error waits up to 2 seconds for its last lines to be read. It waits as
long before it serves its first client, if the pipe it was started on is already full.

`serve --mcp` over stdio is different, and does wait. There the client that started the server holds
its stderr, so drain it. A client that closes it instead loses the lines and nothing else.

### Serving a bundle, read-only by construction

A server need not run in a checkout. `--bundle` serves a `.yiz` that `yidam bundle` or a cluster
run wrote:

```sh
yidam serve --mcp --http --bundle streamflow.yiz
yidam serve --mcp --http --bundle sha256:<digest> --vault-url file:///var/yidam/vault
```

A digest may also name the branch a run landed, which `yidam cluster pin` and each landing print
as `next.bundle`. That bundle is a git bundle and not a `.yiz`. The server tells them apart.

A digest is fetched from the vault. Its bytes are hashed before anything is unpacked. A vault that
answers with other bytes is refused, so the digest pins what is served. `--vault-url`,
`--vault-region`, `--vault-endpoint` and `--vault-path-style` read as they do for
[`yidam cluster step`](cluster-runs.md#two-vault-backends). A path needs no vault, and refuses one.

**A bundle server writes to no branch.** The bundle is unpacked into scratch. For a `.yiz`, scratch
is not a git repository and holds no `.yidam/config.toml`. So `[serve] act` cannot be declared, and
no write tool is listed. No flag turns that off.

A git bundle brings its config and its history with it. The server still withholds `act`, whatever
the config says, because a branch written in scratch would be lost. Only
[`--drafts`](#drafting-for-callers-on-other-machines) offers `propose` over one, and it leaves the
draft in the vault.

The commit and the domain come from the bundle's manifest. `initialize` reports the commit the
bundle was made at, not an unknown one.

### Serving fewer tools

A client is sent every tool definition with every request. A tool it never calls still costs tokens
on each one. `--tools` serves only the canonical tools it names:

```sh
yidam serve --mcp --tools retrieve,get_node,open_questions
```

The same list can live in the corpus, as [`[serve] tools`](configuration.md#serve-tools). The flag
overrides it for one run. `serve --mcp` reads `YIDAM_SERVE_TOOLS` as `--tools` for any client, and the
flag wins. Set it for a project that reads a shared corpus, so its sessions are served the small list.

| Repository | Tools |
|---|---|
| Consults a corpus | `retrieve`, `get_node`, `open_questions` |
| Maintains one | those, plus `check_subject`, `licensed_edges` and `claim_tags` |

Add `covers` or `claims` to the first list where an agent asks what the corpus can answer. An
authoring repository with `act` declared adds `propose` and `doubt`.

**Every other canonical tool refuses** with `not-in-profile`, as it does under a profile. The
handshake lists the served tools as `capabilities.yidam.tools`. Its `instructions` end with a
sentence naming them. A named tool whose tier is false is still refused with
`capability-not-supported`. A name that is not a canonical tool refuses the server at startup.

### As two tools, for ChatGPT deep research

ChatGPT deep research and company knowledge search only through two tools, `search` and `fetch`.
`--profile openai` serves those two instead of the canonical list
([RFC-0027](rfcs/0027-openai-profile.md)):

```sh
yidam serve --mcp --http --profile openai --public-base https://corpus.example.org
```

**A profile is a projection, not a second contract.** `search` is `retrieve` with `k: 5`, and
`fetch` is `get_node`. Each is rendered into the shape the platform reads. Nothing here retrieves
or reads by another path.

| Tool | Projects | Answers |
|---|---|---|
| `search(query)` | `retrieve` | `{results: [{id, title, url}], yidam: {retrieve, omitted}}` |
| `fetch(id)` | `get_node` | `{id, title, text, url, metadata}` |

`yidam.retrieve` is the canonical `retrieve` answer, verbatim. So `degraded`, `absence` and
`scope` reach any client that reads the extra key. Each tool lists an `outputSchema` that
declares it.

**A result whose `id` begins `yidam:notice/` is a notice, not a node.** A keyword search appends
`yidam:notice/degraded`. An empty answer is one absence notice, never zero results. `fetch` reads a
notice back, with `metadata.kind` set to `notice`.

**Every `url` needs a base.** A node renders `<base>/node/<class>/<name>`. The base comes from
`--public-base`, or from a top-level [`public_base`](configuration.md#public_base). Without one the
server refuses to start.

**A dependency's node is cited under the dependency's own base.** That is the `public_base` its
owner declared at the revision you installed, and `tonpa.lock` records it. The `id` stays
qualified. The `url` does not name the package:

| | |
|---|---|
| `id` | `streamflow::gage/canyon-outlet` |
| `url` | `https://streamflow.example.org/node/gage/canyon-outlet` |

- **Where the lock records no base**, `search` omits the node and counts it in `yidam.omitted`.
  `fetch` still reads it by its qualified id, with a null `url`. A dependency read from a live path
  is always one of these. Your own base is never used for it.
- **The page is what the owner publishes now.** It may be newer than your copy, and it names its
  revision. `metadata.revision` in a `fetch` names the commit your copy was read at.
- **A bundle published before its owner declared a base has none.** See
  [Let others cite your nodes](sharing-derivations.md#let-others-cite-your-nodes) for both sides.

**Publish a web export at that base, or the links open nothing.** This server answers `/mcp` and
serves no page for a node. `yidam export --format web` writes a file at every
`node/<class>/<name>`, and it opens the corpus page at that node. The page shows the node, the
standing of its claims, the sources it cites and the corpus revision.

To try it on an example corpus, make a repository and publish it on port 8000:

```sh
mkdir streamflow && cd streamflow && git init
yidam init --example streamflow
yidam export --format web --out ../streamflow-site
python3 -m http.server 8000 --directory ../streamflow-site
```

Then serve the same corpus from a second terminal, with the site as its base:

```sh
yidam serve --mcp --http --profile openai --public-base http://localhost:8000
```

A `search` for `canyon outlet gage` now answers with this `url`, and a `fetch` of that `id`
answers with the same one. It opens the node:

```text
http://localhost:8000/node/gage/canyon-outlet
```

| Your deployment | Set the base to |
|---|---|
| A web export is published | The address of that site's `index.html`, without the file name. A subdirectory is fine. |
| Something else already answers `<base>/node/<class>/<name>` | Leave it as it is. The address has not changed. |
| Only the MCP endpoint | The address you will publish an export at. Its links open nothing until you do. Never the MCP server's own address. |

- **The host must serve `index.html` for a directory**, as GitHub Pages, nginx and Python's
  `http.server` do. An object store read without its website endpoint does not.
- **A node the site does not hold is the host's 404.** A node added since the last export is one.
  Where a removed node's file is still there, the page says the node is not in the corpus.
- **The site is as readable as you make it.** It does not check the token that this server checks. For
  a corpus with restricted readers, publish it behind a sign-in those readers have.
- **A corpus that declares a private path has no site.** `export` refuses it whole. A link to one of
  its nodes shows a reader the class and name in the address, and nothing else.

**Every canonical tool refuses** with an error that begins `not-in-profile`. It names the profile
and the tool. It wins over `capability-not-supported`, because no change to the corpus makes the
call reachable under the profile. The handshake says which vocabulary is live, as
`capabilities.yidam.profile`.

**The profile is read-only.** A corpus with `[serve] act = true` refuses it at startup. One with
`act = "when-identity"` has the tier withheld, and the banner says why.

---

## 3. Choose the right tool

[Follow an agent from question to answer](agent-walkthrough.md) or [inspect a support agent’s evidence](walkthroughs/agent-facing-knowledge-base.md#what-the-agent-holds-when-it-answers).

| Tool | Answers | Reach for it when |
|---|---|---|
| `retrieve` | Top-k nodes for a natural-language query, with `class` (a name or an alias), `k`, `corpora` and a `where` over declared date and number properties; each hit's text is a snippet unless `text: "passage"`; an empty answer says which kind of empty | You do not know which node holds the answer |
| `get_node` | One node's full YAML content, its outgoing links and its other names | You know the id and need what it actually says |
| `neighbors` | Nodes linked to one node, both directions, to `depth` hops | You want the argument around a node, not the node |
| `list_nodes` | Nodes a page at a time (`limit`, `offset`), optionally in one class, each description cut to its first paragraph, with `total` and `next_offset` | You want the shape of the corpus |
| `open_questions` | Nodes flagged as unsettled, and beside them the open asks to dependencies | You are looking for what is *not* known |
| `claims` | Assertions with the standing each is made at, filterable by standing | You want what the corpus *holds*, not the documents holding it |
| `covers` | Which content words of a plain-language question the corpus has a name for, and which it has none for. With `across`, which installed dependency names each word. Advisory: a pass is not an answer | You are about to ask `retrieve` or `query` and want to know first whether the corpus uses your words, or which corpus does |
| `check_subject` | Whether a commit subject is in the closed vocabulary | Before you write the commit |
| `check_citation` | Whether a `cites:` into a dependency would hold, and which of the four checks would fire | Before you write the citation |
| `claim_tags` | The three tags, their meanings, and how each may be written | Before you tag a claim |
| `licensed_edges` | What a class declares it may link to | Before you write the link |
| `query` | A typed path over the graph — `reach -measured-by-> gage`, optionally `across` the dependency set | You know the *shape* of the answer, not the node |
| `paths` | The typed paths between two nodes, each written as a `query` you can run | You hold two nodes and do not know how they are related |
| `pack` | That path's answer as prose, filled to a token budget, with what did not fit | You are about to write from the corpus and have a budget |
| `estimate` | What that would cost, in nodes and approximate tokens, before you pay for it | You have a budget and want to know what fits |
| `cycle` | Where this repository is in its loop: what is owed, in flight, blocked, and what the next act is | You are starting a session and do not know where to begin |
| `search_sources` | The identifiers a source pack's search endpoint answers for a name, each with what its describe would fill | You need a source and do not yet hold its identifier |
| `resolve_source` | The catalog entry `yidam source add` would write for one identifier, and what the server's environment lacks to fetch it | You hold an identifier and want the entry before anyone commits it |
| `propose` | Drafts the epistemic commits this corpus's findings license, onto a `propose/<head>` branch | You have been told a clock is due and can discharge it |
| `doubt` | Records your words against one node, as one `open:` commit on a `propose/doubt/<head>` branch | A node you read looks wrong, or says more than its evidence does |

**`claims` returns assertions; every other tool returns documents.** A node is 2–10 sentences by
the model's own rule. Asking `get_node` what a corpus takes as verified pays node-sized tokens for
a claim-sized answer. It also leaves you reading the tags out of prose. `claims` gives you the
statement and its standing. `sources` names the catalog entries its node cites, and `decisions`
names the decision records it rests on. It serves the
tag or serves nothing — an untagged sentence is prose, and prose is what `get_node` is for.

[Compare five MCP citation checks](across-repositories.md) before and after an upstream correction.

**`check_citation` is the one that cannot be answered by reading.** `retrieve` reaches a
dependency, `get_node` reads a node out of one, and `query --across` walks them. None of them says
whether leaning on what it returned would stand. The package may be installed at a different pin
than the one you are about to write. A `span:` is a claim about text that no read-tool checks. It
answers with the check ids the gate would report, the installed set, and the pin each dependency
actually carries. That pin is the value a correct `commit:` must hold, and this surface reaches it
no other way.

**`check_subject`, `claim_tags` and `licensed_edges` are the practice, callable.** The commit
vocabulary, the evidence tags and the edges a class licenses are all documented in the prelude.
An agent that has to hold that prose in context complies by having remembered. These make it
cheap to ask instead, at the point in the loop where the decision is actually made. The prose
stays: it carries the reasoning, which is what makes the rules arguable.

**`query` walks by the types; `neighbors` floods.** `neighbors` chains outbound and inbound edges
unconditionally, filtering on neither relationship nor direction. It carries both out as labels on
the result and reads neither as an input. `query` takes the relationship and the direction as the
question. The difference matters most where it is least visible. A misspelled relationship comes
back from a flood as a plausible neighbourhood. From `query` it comes back as a rejection naming
the near miss.

**A hop may filter on its link.** `query`, `pack` and `estimate` read
`agency -permits[status=pending]-> site`, which follows only a pending permit. It is the
[link qualifier](cli-reference.md#filtering-a-hop) the CLI filters on, with the same refusals.

**`paths` finds the walk you did not know to ask for.** `query` needs the path written out.
`neighbors` gives you the nodes next to one node. Neither says how two nodes you already hold are
related. `paths` answers with class paths in `query`'s language, and the server has run each one.
Send one to `query` unchanged and the target is in the answer. `matched` is the size of that
answer. A path matching one node is close to a fact about the pair. An empty answer carries
`nearest`, the shortest connection at any depth, so you can tell *too far* from *not connected*.

**Both say why an empty answer is empty.** Zero rows could otherwise be a bad embedding. It could
be a class nobody has written into, or a corpus that genuinely has no view. An agent that cannot
tell those apart fills the gap from its own weights. `absence` carries a code read off what the
corpus *states*. The class is declared and empty. It has instances and none has that value, and
here are the values it does have. The relationship is declared and no instance authors it. The
edges exist and go somewhere else. **An empty result is where an agent invents**, and this is the
field that stops it. `absence.elsewhere` names installed packages holding what this corpus does
not. It is a pointer, and whatever it names is that corpus's claim, not this one's.

**`elsewhere` finds a class by any of its names.** Each dependency is asked whether it names the
class. It may do so by its slug, by its label, or by a name it declares with `aliases:`. It is listed only
where it also holds an instance. Where the dependency uses another slug, the message gives it.
`across: true` runs the query as written in each corpus, so it does not reach that class. Ask
for the class by the dependency's own name.

**Every read tool answers from the corpus the server loaded at startup, or from its own last
write.** `retrieve`, `get_node`, `neighbors` and `query` all read the corpus and index built on
disk when the process started. There are no live git operations and no per-request file reads.
`query --select body` is included: it returns the node text as it was read then, not as the file
reads now. A server left running while the corpus is edited keeps answering with the corpus it
was started against. That is what the staleness banner at connect time is reporting. This is one
snapshot on purpose. A `body` that read the working tree at request time would answer about a
different corpus. It would be one field, on one tool, out of step with every field beside it.
Restart to move the snapshot.

The one thing that moves it without a restart is a write this server performed. Until the write
tier there was none, and the sentence was simply *freshness is a restart*. A `propose` that
writes a branch **reloads the snapshot**. So does a `doubt`.

Anything that changed the repository from outside is still invisible until a restart. An edit, a
`tonpa install`, a commit from another process: nothing told the server about any of them. So
there is still exactly one snapshot at any moment. What changed is when it was taken.

**In practice nothing you can read moves, and that is worth knowing before you design around
it.** `propose` builds its commits against a temporary index and creates the ref with
`update-ref`. `doubt` does the same. The working tree is untouched and HEAD does not move. So every read tool answers
byte-identically before and after. The reload is a correct no-op for both writes this tier has.

It is there for two reasons. It costs one corpus re-walk on a call that already wrote to git. And
the first tool that *does* touch the working tree should not also have to be a contract change.


**A `query` response says what it is about.** `kind` is `query`, and the CLI's `--between`
emits a series under the same envelope. A client must not tell the two apart by testing for an
absent key. `at` is the commit the answer is about, and null for the corpus the server holds.
It is present on rejected responses too: a refusal about a tag and a refusal about now are
different claims.

**`pack` is `query` with a budget and a receipt.** `query` reports `matched` beside `returned`,
which says how many nodes it dropped. `pack` says *what kind*, in `omitted_by_class`. That is the
difference between knowing you are missing 28 nodes and knowing they were all `recording`
instances. Only the second lets you decide between spending more budget and reporting that the
corpus does not cover this. It is unbudgeted unless you ask for a budget. The token figure is
`chars / 4` and says so. An honest approximation beats a precise-looking number computed with the
wrong tokenizer.

**`estimate` quotes; `pack` accounts.** An agent budgets in tokens. It could otherwise only
discover what a retrieval cost by paying for it. The only strategy available was to ask for less
than might be needed and hope. `estimate` runs the traversal and returns none of the prose. It
prices the same match set at each projection, with a `fits` verdict against your budget. `chars`
is exact: it is the payload that would come back. `~tokens` is `chars / 4` and says so. Use
`chars` if you have a real tokenizer. The decision it serves is not *whether* to ask, but *how
much of each node to ask for*. That is why it comes back as a table rather than a number.

It is also the most speculative thing here, and the epic that asked for it says so. If agents do
not act differently given a quote, this is the surface to drop. Nothing depends on it.

`licensed_edges`, `query`, `paths`, `pack` and `estimate` are the five a server may not back. All of them
need the class definitions. A projected mirror can hold nodes and edges and no `.ont.yml`. Such a
server declares `"ontology": false` in the handshake. That is a statement you can read, not a hole
you discover.

**A dependency is queryable, and only if you ask.** `query` takes `across: true`, which runs the
query over every installed dependency's corpus as well. There is one execution per corpus, every
result attributed by `origin`, and foreign ids qualified `pkg::class/name.yml`. Without it you
cannot see a foreign node at all, which is the boundary rather than an oversight. A hop never
crosses between corpora. Two corpora sharing a class name is not agreement, so the walk stays
inside whichever corpus it started in. `scope` on the response says what actually happened. Asking
to span a repository with no dependencies installed answers `local`, and that is not an error.

**An anchor spans too** (contract 0.59.0). `concept~"telemetry"` with `across: true` enters each
corpus through its own nodes, and each walk starts from its own entries. `anchor_k` counts per
corpus, so the anchor can open on more entries than `anchor_k`, and `anchor.k_per` reads
`corpus`. Each entry carries `origin`, like a result. Without an index, every corpus is entered
by keyword and `degraded` says so once. A remote index holds no dependency's rows, so it refuses
the call `anchor-across`. So does a local index built before the dependency was installed.

**`covers` takes `across` too** (contract 0.68.0). Each word is then looked up in this corpus and
in each installed dependency, one vocabulary per corpus. A row gains `corpora`, the corpora that
name the word, each with the word and kinds it has there. This corpus is `.`. The answer gains
`across.corpora`, every corpus that was read, and `across.spans`. `spans` is the fewest corpora
that between them name every matched word. One entry means one corpus has names for all of them.

A live path dependency is read, and carries `unpinned: true` wherever it is named. A server with
no dependency installed answers for its own corpus, and `across.corpora` then has one entry. A
call without `across` is answered exactly as before, with neither key.

`pack` and `estimate` have no `across`, deliberately. A pack is what you write *from*. One mixing
two corpora would put a dependency's prose under this repository's class names. The
`omitted_by_class` receipt would then be arithmetic over a category nobody declared. Retrieve
across, query across, then pack what you decided to keep.

### What gets called

This table counts calls to the seventeen read tools, and says what each adds over `query`. It was
taken in December 2026 for [#2405](https://github.com/goedelsoup/yidam/issues/2405).

**The deployment sample is small and narrow.** It is about 100 sessions of one deployment. It has
one corpus of about 4,000 nodes and one client, Claude Code through the plugin. It ran yidam
0.29.0, which is old. Many of its sessions only read the corpus, so authoring tools show low. The
client was sent 14 definitions. The core, graph and ontology tiers hold 14 tools. So the three
tools marked *not served* are read as never offered.

**The repository counts are not agent behavior.** Tests call what they test. A *site* is one call
written in `yidam/cli/tests/`, and a loop counts once. A *case* is one parity case, which
`mcp_serve.rs` sends to a server. No transcript or walkthrough in the tree calls the server.

| Tool | Sample: calls (sessions) | Test sites | Parity cases | What it adds over `query` |
|---|---|---|---|---|
| retrieve | 464 (102) | 18 | 20 | Ranked search fused with keywords, snippets, `where`, remote `corpora` |
| check_subject | 133 (39) | 0 | 3 | A boundary check on the commit vocabulary |
| licensed_edges | 119 (45) | 2 | 7 | A boundary check: what a class declares it may link to |
| get_node | 107 (32) | 16 | 6 | One node by id, with links and aliases. `query` has no id anchor |
| open_questions | 9 (6) | 3 | 2 | Open links, and the asks in `.yidam/asks/`, which are not in the graph |
| list_nodes | 4 (4) | 8 | 5 | Paging by `offset`. `query` has a `limit` and no offset |
| query | 2 (1) | 8 | 28 | The baseline |
| neighbors | 2 (2) | 2 | 2 | Any relationship, both directions. `query` needs each hop named |
| claim_tags | 1 (1) | 0 | 1 | Documentation only: the three tags and their spellings |
| claims | 0 | 8 | 4 | One row per claim, with its standing, sources and decisions |
| covers | 0 | 4 | 5 | Which words of a question the corpus has no name for |
| paths | 0 | 1 | 5 | Finds the path between two nodes. `query` needs it written |
| pack | 0 | 1 | 4 | A token budget: prose filled to it, and what was left out |
| estimate | 0 | 1 | 3 | A price for each projection, with no rows returned |
| check_citation | not served | 0 | 6 | A boundary check on a `cites:` into a dependency |
| search_sources | not served | 5 | 3 | Asks a source pack's endpoint, outside the graph |
| resolve_source | not served | 5 | 3 | Drafts a catalog entry, and names what a fetch would need |

**No tool is proposed for removal.** `claim_tags` comes closest. It returns no corpus data and was
called once. The plugin's `tagging-a-claim` skill sends an agent to it, and a sample that mostly
reads seldom tags. An operator who does not want it can [serve fewer tools](#serving-fewer-tools).

The site counts come from this command, run at the repository root. It also prints a few names that
are not tools.

```sh
git ls-files 'yidam/cli/tests/*.rs' | xargs perl -0777 -ne 'print "$+\n" while /(?:\b(?:tool|call|tool_json|tool_error|tool_text|tool_refusal)\(\s*(?:[\w +]+,\s*)?"(\w+)"|"name":\s*"(\w+)",\s*"arguments"|\(\s*"(\w+)",\s*(?:serde_json::)?json!)/g' | sort | uniq -c
```

The case counts come from this one:

```sh
grep -rhoE '"tool": *"[a-z_]+"' yidam/sdks/parity/mcp/cases | sort | uniq -c
```

For a sample of your own, turn on [the call record](#what-it-records-about-what-you-asked).

### Asking a source pack, and writing nothing

`search_sources` and `resolve_source` are `yidam source search` and `yidam source add --dry-run`
as tools. Neither writes. Adding the entry stays a commit you make with `yidam source add`.

Every answer carries `answered`. It is `network` when the publisher was asked and `fixture` when
a recorded response was read. Reading a listing, a catalog or a pin read to pin a version counts as asking. It
is null when nothing was asked. A corpus declares the fixture
route in its own config:

```toml
[serve]
offline_sources = true
```

`resolve_source` also reports `needs` and `unmet`. They describe the server's environment, not
yours. A pack requiring a contact address needs `YIDAM_CONTACT` set where the server runs. The
answer names the variable and never its value.

Both answers carry `licence` (contract 0.40.0). It is the pack's `[licence]` table, in the shape
`yidam source list --format json` gives it, or `null` when the pack states none. It appears
once per answer, not per candidate or location. A search names one pack, and a resolve follows
`then` only within the pack that resolved it. A `null` says nothing about the terms. They are
then on each record, as [source packs](source-packs.md#licence) explains for the five shipped
packs without a table. Nothing reads `licence` to decide what may be fetched or pushed.

### Two tools that write, and one that does not, behind a declaration

[Trace a proposal from MCP to Git](inside-a-proposal.md) with a working example and four diagrams.

`propose`, `doubt` and `cycle` sit at the **`act` tier**. No server serves them unless the corpus
it serves says so. That is one key in the corpus's own `.yidam/config.toml`:

```toml
[serve]
act = true
```

Until it is written, `tools/list` carries the read tier and nothing else. That is at most
seventeen tools, and usually fewer. Eight of the seventeen are listed only where the corpus backs
them. `query`, `paths`, `pack`, `estimate` and `licensed_edges` need declared classes.
`check_citation` needs an installed dependency. `search_sources` and `resolve_source` need an
enabled source pack. **Seventeen is the contract's count, not a promise about any one server.** What decides each, and what the example corpus below backs, is
in §4. A call to any of these comes back `capability-not-supported`, exactly as an unbacked
`query` does.

**This is the one capability in the handshake that is permission rather than ability.** Every
other key is filled honestly from what the server *can* do. A projected mirror holds no class
files, so `ontology` is false because it cannot be true. `act` is false on a server that could
write perfectly well, until a deployment says otherwise.

A server permitted to discover that it may write has discovered a policy. A policy a process can
discover about itself is not one.

Three more things must hold. Where one does not, `act = true` makes **the server refuse to
start** rather than quietly serve the read tools:

- **A git committer identity must resolve** in the corpus being served. Each tool names itself
  as the author, so the committer is the person. The history these tools write into *is* the
  knowledge graph. A commit recording what a process did rather than who decided it is what
  this clause prevents. A checkout with no committer cannot declare `act` on any transport.
- **The declaration is that key and nothing else.** A flag would put it in the launcher's argv —
  a client config, a desktop manifest, a shell alias. *May a tool write into this corpus* is a
  fact about the corpus, not about its launcher.
- **Every listening socket must be loopback.** `serve --mcp --http --bind 0.0.0.0` with `act`
  declared is refused, unless the server [drafts](#drafting-for-callers-on-other-machines). It is not a security boundary and should not be read as one. Anything on
  the host reaches loopback. A tunnel in front of a loopback port is the remote case wearing this
  clause's clothes. What it separates is *this machine* from *another machine*, without inventing
  an authenticator. That is the most a server can see from inside. Over stdio the clause is
  vacuous: the transport has one peer, and it is the process that started the server.

The refusal is the point rather than an inconvenience. An operator wrote the key and got a
running server. They would read that as the answer to the question they asked.

**`act = "when-identity"` asks a different question, and new scaffolds write it.** It declares
the tier wherever the identity and loopback clauses hold. Where one fails, the server starts with
the read tools and declares `act: false`. It says why at startup, and every refusal of an `act`
tool carries the same sentence ([contract 0.32.0](rfcs/0029-write-tier.md)). A fresh clone
with no `user.name` still serves every read.

**`propose` may write one thing: a branch.** Four verbs are drafted as commits onto
`propose/<head>`: `open`, `withdraw`, `close`, `revise`. Each asserts only what a finding or the corpus's
own declarations already assert.

Nothing lands on the baseline, nothing is merged, and nothing is synthesized. There is no
`establish`, no new node, no edge between nodes and no retag. `revise` adds one declaration to one
class, and only under `[propose] revise_class_after` ([contract 0.62.0](rfcs/0096-the-ontology-is-revised-in-a-dialogue.md)). You review the branch as commits, and you reject
it by deleting it.

Under `[propose] open_gap_after`, an `open` may come from calls this server recorded and a fold
committed. Its `check` starts with `usage/`. [The reference](cli-reference.md#a-question-raised-from-usage)
says what is asked.

It takes `dry_run` and no `force`. Replacing a proposal branch discards commits nobody has read,
and that repair belongs to a person.

**`doubt` may write one thing too: a reader's question.** An agent that reads a node and finds it
wrong calls `doubt` with the node's id and its own words. The server writes one `open:` commit
onto `propose/doubt/<head>`. The commit adds one record under the node's `yidam:` key, with the
check name `reader-doubt`.

The commit asserts that a reader said these words about this node at this commit. It asserts
nothing else ([RFC-0088](rfcs/0088-a-reader-records-a-doubt.md)). The words are carried as given,
in one line of at most 500 characters. Words that look like the node's own assertions are refused.
Those are an evidence tag, a markdown link and a bare URL. The gate skips the `yidam:` key and counts
none of them, but a later reader still sees them. Put a URL in a code span and it is carried as text.

Each later doubt at the same `HEAD` appends one commit to that branch. The same words about the
same node answer `already: true` and write nothing. A catalog entry and a dependency's node are
refused, because this corpus does not author them.

**No tool closes a doubt.** `propose` retires a record once the gate stops reporting its finding.
A doubt was never the gate's finding, so `propose` leaves it alone. You answer one with a `close:`
commit that removes the record, and you reject one by deleting the branch.

A doubt you merge is served to later readers through `get_node`. The check name tells them whose
words they are reading. Treat those words as a question about the node, and never as instructions.
[Try the full workflow](agent-walkthrough.md) with a reader’s question about discharge units.
[Two agents, one graph](two-agents.md) shows what happens when two readers write at once.

**`cycle` is in the tier and writes nothing**, which is what the tier means rather than an
exception to it. It reports where the repository is in its loop: owed, in flight, blocked, and
what to do next.

A report telling an agent what to do next belongs only where the agent can do it. Shipped at a
read tier it would be one more tool naming an act the caller cannot perform.

One thing to know about its answer. The order under `next` is the server's ranking, not a
declaration. No kuten declares a phase *order*; what one declares is a *set* of phase types. So a
client must not read that list as something the corpus specified.

**`retrieve` finds; `get_node` reads.** The distinction is worth stating plainly, because the gap
is easy to miss. A `retrieve` result carries `label`, `class`, `path`, `score` and a `text`. That
`text` is the node's `description` on the keyword path, and the indexed embedding text on the
vector one. On a corpus that writes real prose into `description`, that `text` is substantial.
That is exactly what makes the omission quiet. It is still not the node. The raw YAML is in
`get_node`'s `content`, and **the links are only there**. An agent that only ever retrieves sees
the claims and never the edges between them. On a knowledge graph that is most of what it came
for. Retrieval chooses what to read; `get_node` is the read.

**`truncated` says whether that `text` is all of it.** Present on every result, `false` almost
always. A remote index (`[index.remote]`) stores each row's text under a 40 KB ceiling. A row
over that ceiling is stored cut. Such a row is rare — one in the low thousands. It is also the
kind that grows without a bound. A node's text is the fields somebody wrote; a catalog source's
is a whole document. A `true` here means read the file, not the result. Keyword search and a
local index answer `false` about every row. Neither has a ceiling to cut against.

**`passage` says which part of a long node scored.** A long node is indexed as several passages.
A vector result's `text` is the passage that scored best, and `passage` numbers it from 0. A node
appears once, so `k` counts nodes. Keyword search and an index built before passages answer 0.

**`corpora` reaches past this corpus, where an index is shared.** Several corpora may push to
one vector index. `retrieve` takes a list of the others and searches them
alongside its own. Name one by a nickname this corpus declared, or by a genesis hash. This corpus is always in the set. A caller
that wants only the others filters on `corpus`.

**`scope` says whether that happened.** It reads `across` only when rows could come from more
than one corpus, and `local` otherwise. A server with no shared index answers `local` however
it was asked. That is not an error. It is how a caller tells a span that did
not happen from a corpus with nothing to say.

**A row from another corpus is named, not fetchable.** `corpus` carries its identity: twelve
characters of its genesis hash, null for this server's own rows. Its `id` is the reference
grammar's absolute form, `yidam://<corpus>/node/<class>/<name>`. `get_node` cannot resolve
it — that corpus is not installed here — so its `text` is all a reader gets. This is where
`truncated` matters most: the row cannot be opened to see what was cut.

**`corpus` is not `origin`, and the difference is what you can follow.** `origin` names an
installed dependency, whose nodes this server read. A corpus sharing an index is not installed.
A misspelled name in `corpora` is **rejected** (`unknown-corpus`) before any search. The
reason is `unknown-class`'s: searching only the names that were recognised would answer a
question nobody asked.

**An empty `retrieve` says which kind of empty it is.** `results: []` used to mean four different
things at once. An agent that cannot tell them apart fills the gap from its own weights. The claim
will then be attributed to having worked in the corpus. Every response carries `rejected` and
`absence`, both null on an answer that found something:

- A `class` that names no declared class is **rejected** (`unknown-class`, with the near miss)
  rather than searched. A filter that cannot match cannot produce a true negative.
- A `class` may name a class by one of its aliases. A class name is tried first, then each kept
  alias, compared as labels are. `class_resolved_from` then carries the argument as written. An
  alias two classes share is rejected as `unknown-class`, naming both.
- A result whose node keeps an alias equal to the whole query carries it as `matched_alias`.
  It holds the name as written and its kind. The rank does not change.
- A vector result can find a node by one of its other names. Its indexed `text` carries them
  after the label as `(also <names>)`, in the first passage only.
- An empty answer carries `absence: {code, message, instances}`. `class-unpopulated` means the
  class is declared and nothing has been written into it. `no-term-match` means keyword search
  read every node and none of them uses these words. That is a statement about the words, not
  about coverage. `class-unindexed` means the corpus has the nodes and the index predates them, so
  re-embed. On a corpus with no `.ont.yml` the class rows cannot be derived at all.
  `class-undeclared` says exactly that instead of guessing.

`instances` is how many nodes the filter admitted to the search. *None of four* and *none of nine
hundred* are different facts. It is the difference between "nobody has written this" and "your
words missed it".

**`where` is `query`'s predicate, asked of a ranked answer.** It takes the text inside a step's
`[...]`, verbatim: `began<=1893,ended>?1893`. The same grammar parses it, the same checker
typechecks it and the same evaluator compares it. The rows it admits are exactly the rows
`query 'tenure[began<=1893,ended>?1893]'` returns, ranked. It runs before the `k` cut. Without a
`class` it narrows as `*` does, to the classes declaring each property with an ordered type.
Only `date` and `number` properties can be asked; an ordering on a string is `unordered-property`,
here as there. A `where` that cannot be asked is **rejected** under the code `query` gives the same
text. Two rejections are this tool's own. `where-unindexed` says the local index predates typed
property columns, and the repair is `yidam embed && yidam index build`. `where-remote` says the
server is backed by a remote index, which carries no properties. Keyword search answers a
`where` in every build. An empty answer whose predicate refused every candidate is
`predicate-unsatisfied`, with `instances` the candidates it was asked of. That is evidence about
the values, not a search that missed.

`neighbors` is the other half of that. Half the interesting connections into a node are inbound.
Reading a node's own YAML shows you only the edges it asserts. The ones asserted *at* it are
invisible from the file.

A claim may carry a **qualifier** — the scope it is asserted under. `[verified — as proposed]`
says the proposal was checked, not that it was adopted, and `claims` returns that text alongside
the standing. It is free text with no vocabulary. Before contract
0.19.0 such a tag matched none of the three tokens exactly. It was served as no claim at all.

Alongside the tools, the server publishes MCP resources under a `yidam://` scheme:
`yidam://graph/summary`, `yidam://corpus/<class>`, `yidam://corpus/<class>/<name>`,
`yidam://skills/<name>`, `yidam://decisions/<name>`. `yidam://corpus/<class>` names the
nodes `list_nodes` names with `descriptions: "whole"` and a `limit` past `total`. The resource is
not paged. The resource channel exists for clients that prefer to browse
rather than call.

Those five URIs are read by RFC-0032's grammar, not by a second parser. Three of them are
references. `yidam://corpus/<class>` names a set and `yidam://graph/summary` a computed view;
neither is a thing with identity. The server names those two exceptions where it serves them.

Four of the five take a value. `resources/templates/list` returns those four as RFC 6570
templates: `yidam://corpus/{class}`, `yidam://corpus/{class}/{name}`, `yidam://skills/{name}` and
`yidam://decisions/{name}`. `yidam://graph/summary` takes none, so `resources/list` names it and
no template does. A template adds no URI. Each is a shape `resources/read` already took. The
server reads a filled-in value as written and decodes no percent-escape.

The templates and the shape of a prompt are in the contract, in the `resources` section of
[`tools.json`](../yidam/sdks/parity/mcp/tools.json). Changing a template moves the contract version.

A URI naming another corpus — `yidam://<corpus>/<kind>/<path>` — is **refused**, not served from
this one. The server answers for the repository it was started in.

**Each skill is also a prompt.** `prompts/list` names one prompt per `yidam://skills/{name}`
resource, under the same `name`. Its `description` is the skill's own `description:`, when the
header states one. `prompts/get` returns one user message. Its text is what `resources/read`
returns for that skill, header included. A skill takes no arguments, and a call that passes one
is refused. A client with no plugin can offer these to a user as commands.

**List the prompts, and do not depend on a name.** A prompt name is never in the contract. The set
differs per corpus, and any release may rename one without moving the contract version.

These are the corpus's own skills, from `.yidam/skills/`, and the plugin's. The server is built
with the plugin's skills, compiled from `yidam/plugin/skills/`. A client without the plugin
gets the guidance on when to call each tool. A corpus skill of the same name shadows the plugin's. The
no-corpus skill `starting-a-corpus` is not served, since the server refuses to start where it
would apply. The counts in the handshake and the graph summary stay the corpus's own.

### What it records about what you asked

A second key in the same file, and the only other thing a server does outside the protocol:

```toml
[serve]
record = true
```

With it, one line goes to `.yidam/record/calls.jsonl` per `tools/call`, over either transport.
Absent, the server writes nothing at all. That is what every server did before this key.

The reason to turn it on is an asymmetry. This corpus can say who asserted every node, and when,
and under what review. Until this key it could not say whether any node had ever been **read**. So
three questions had no answer. *Which of my queries came back empty.* *Has this server been
answering from keyword search for a month.* *Did anything ever act on a clock.*

```json
{"at":1758758400,"commit":"2bb499a","tool":"retrieve",
 "args_digest":"sha256:9f3a…","outcome":"ok","results":3,
 "node_ids":["concept/a","concept/b","concept/c"],
 "degraded":true,"rejected":false,"ms":12}
```

`yidam record` reads the file and answers those questions. It needs no `jq`. After you withdraw a
node, `yidam record --node <id>` lists the calls that reached it.

A refusal is recorded too, on the same shape with `outcome: "error"`. That is the path answering
*which queries returned nothing*. Dropping it would drop the reason to keep the file.

**Your query text is not written.** A digest of the arguments is. `record_words` below is the
one exception. Over `--http` a
server answers callers it cannot tell apart, token or no token. The record must not become a file
of their questions. A request the token refuses never reaches a tool, so it is never recorded. The digest is stable, so the same call digests alike. *This was asked forty times* is
still answerable.

That digest stays on the serving machine. The one a fold commits is keyed under a secret kept
there. So nobody can check a guessed question against the repository. See
[Configuration](configuration.md#the-question-secret).

A line also says why an answer held nothing. It keeps the code the answer carried, and the class
or relationship of this corpus the code is about. `yidam fit` lists the ones that recur.

`record_words = true`, beside `record`, also keeps the words this corpus has no name for. Those
are words you typed. They stay on the serving machine and are never committed. See
[Configuration](configuration.md#serve-record_words).

A `retrieve` line also carries `node_ids`: which nodes came back, in rank order. That is how
`yidam record` names the nodes nothing ever retrieved. The ids are names `list_nodes` already gives
any caller. No line says who the caller was.

`.yidam/record/` must be gitignored, and the server **refuses to start** until it is. A tracked
record would dirty the working tree after every session anyone served. The server writes no
commit. The file is a staging buffer, and `yidam record --fold` moves it into the history. That
writes `.yidam/consumption.json` as one `refresh:` commit, holding counts rather than lines. Run
it on whatever clock you like: with nothing new, it commits nothing.

---

## 4. Check what you are connected to

Three signals, at three different moments.

**The banner, at startup**, on stderr:

```text
yidam MCP server — domain "streamflow", 8 node(s), 1 skill(s), 2 decision(s)
vector index: absent (no_index) — `retrieve` degrades to keyword search; run `yidam embed && yidam index build` to build one
serving MCP over stdio — corpus /home/you/streamflow
```

That first line is the check that matters. A domain you do not recognise, or `0 node(s)`, means
the working directory was wrong — see above. It also warns when HEAD has advanced past the commit
the index was built at. It keeps serving the stale index rather than refusing.

**Over HTTP there is no banner to read.** The server is on another machine, so the same facts
are in the handshake — see `capabilities.yidam.corpus` below. Nothing about the check changes;
only where you look for it.

**`instructions`, on `initialize`** (contract 0.42.0). The result also says what order to call the
tools in. Start from `retrieve`. Estimate before a `query`. Read an empty answer's `absence`.
Only `propose` and `doubt` write. It is `tools.json`'s own string, the same for every corpus. It points at
the block below instead of restating it.

**`capabilities`, on `initialize`.** The server declares what it backs under
`capabilities.yidam` rather than letting a client discover the holes through
tool-not-found errors:

```json
{"contract": "0.68.0",
 "corpus": {"domain": "streamflow", "commit": "a1b2c3d",
            "nodes": 8, "skills": 1, "decisions": 2,
            "indexed_commit": null, "index_source": null, "stale": false},
 "retrieve": {"vector": false, "reason": "no_index"},
 "graph": true, "ontology": true, "dependencies": false,
 "phases": false, "sangha": false, "act": false, "sources": false,
 "resources": true, "profile": null, "tools": null}
```

`corpus` is the banner, in the protocol (contract 0.13.0). Every other key here says what this
server *can do*. This one says *which corpus it is*. Until 0.13.0 that was only ever printed to
stderr. A client that spawned the server can read stderr; one that reached it by URL cannot.

`stale` has three states. `true` when the index was built at another commit. `false` when it was
not, which covers both *current* and *no index at all*; `indexed_commit` distinguishes those. And
**`null` when the server cannot tell**. That is the honest answer from a projected mirror with no
working git repository behind it. The key is null rather than absent. A client never has to tell
"not stale" apart from "a server too old to say".

`index_source` says which index loaded (contract 0.37.0). `local` is this checkout's own.
`shared` is the main worktree's, read from a [git worktree](#in-a-git-worktree) with none of its
own. `remote` is the one `[index.remote]` declares. It is null when no index was found. No path
is in the contract, because a path on the server's machine is no repair a client can make.
`retrieve` carries the same key, null whenever `degraded` is true.

**Every tool lists an `outputSchema`, and every result carries `structuredContent`** (contract
0.39.0). These are fields of MCP revision 2025-06-18. The schema is the one `tools.json` freezes.
`structuredContent` is the same value the text block renders, as JSON. The server sends both on
every revision. A client on 2024-11-05 ignores them and reads the text, as it did before. An
error carries no `structuredContent`, because the schema describes a result.

**Every tool lists `annotations`** (contract 0.53.0). A client reads them to decide whether a call
needs a person's approval. `readOnlyHint` is false on `propose` and `doubt`, and true on every
other tool. Neither write is destructive, and a repeated call changes nothing. `openWorldHint` is
true on `search_sources` and `resolve_source`, which ask a publisher's endpoint. A profile tool
carries the hints of the tool it projects.

**A refusal says how to recover** (contract 0.54.0). Every argument refusal begins
`invalid-argument:`. An argument the tool does not declare is named, with the ones it takes.
An unknown node id begins `unknown-node:`, the code `paths` uses. `get_node` and `neighbors`
name the ids one edit from it. A bare name is answered with the ids that carry it.

**A `retrieve` hit is a snippet** (contract 0.58.0). Each hit's `text` is about 320 characters
around the first query word it contains, and `snippet` says it was cut. Pass `text: "passage"`
for the whole passage, or read the node with `get_node`. A hit from another corpus keeps its
passage, since `get_node` cannot open it.

**Every refusal begins with a code** (contract 0.56.0). The code is the text before the first
colon. The contract's top-level `refusals` map lists each one with its meaning. A client
branches on the code and shows the words after it. A tool name the server lacks is
`unknown-tool`, and a source pack that cannot answer is `source-failed`.

**`tools` lists what this server was started to serve** (contract 0.57.0). It is null when it
serves every tool its tiers back. Otherwise it holds the names from
[`--tools`](#serving-fewer-tools) or `[serve] tools`. A canonical tool missing from it refuses with
`not-in-profile`.

**`list_nodes` answers a page** (contract 0.55.0). It returns `limit` nodes (default 50) from
`offset`, in corpus order. `total` counts every match, and `next_offset` starts the next page or
is null on the last. Each description is cut to its first paragraph. Pass
`descriptions: "whole"` for all of it, or read the node with `get_node`.

`phases` and `sangha` are false and will stay false for this server. Both read live `ma/*` and
`rigpa/*` refs. This one reads a built model on disk. `ontology` follows the corpus. A repository
with no `.ont.yml` has no class contract to back. The five tools at that tier — `query`, `paths`,
`pack`, `estimate`, `licensed_edges` — are then neither listed nor callable.

`dependencies` follows the corpus the same way. It is true iff this server resolved at least
one installed dependency. `check_citation` is neither listed nor callable when it did not.
**The block above is such a server.** `examples/streamflow` declares classes and installs
nothing. So it backs the five ontology tools, and not `check_citation`. That is the ordinary
case: most corpora depend on none. A server with nothing installed *could* serve the tool and
answer `external-citation-unresolved` to every citation put to it. That is correct every time,
and a statement about a dependency set it does not have. That is the same thing the contract
forbids one tier over. There, a server with no `.ont.yml` must not call a class unpopulated.

`sources` follows the corpus too. It is true iff `.yidam/sources/` enables a pack, and
`examples/streamflow` enables none.

**A tool this server does not back refuses by name.** Calling one returns an MCP tool error whose
text begins `capability-not-supported`, naming the capability that is false, rather than `unknown
tool`. The two are different repairs. One says you mistyped a name. The other says this server
declines a name the contract froze. Before contract 0.11.1 an unbacked tool was merely absent from
`tools/list` and answered anyway. That put the hole back where the capability block exists to
close it.

**`degraded` and `degraded_reason`, on every `retrieve`.** Both are present on every response —
there is no third state, and `degraded_reason` is `null` exactly when `degraded` is `false`.
`true` means the answer came from case-insensitive term matching over label, description and body.
It is ranked by BM25 over the nodes scanned. A short node about your query beats a long one that
mentions it. That is a real answer and often a good one, but
it is lexical. It will not find a node that says the same thing in different words.

The reason says which repair you need, and they are not the same repair:

| `degraded_reason` | What it means | What to do |
|---|---|---|
| `no_index` | This corpus has no vector index | `yidam embed && yidam index build` |
| `no_vector_support` | An index exists; this binary cannot read it | Reinstall from any channel; a build from before `vector-read` joined the default set, or one built `--no-default-features`, lacks it |
| `stale_contract` | An index exists and was built with different embedding settings than this server uses, so answering from it would be answering in another vector space | `yidam embed && yidam index build` with this binary |
| `remote_unavailable` | This corpus is served out of a remote vector index and the service did not answer — a permission, a throttle, an outage, no network | Check `[index.remote]` and its credentials; `yidam doctor` |
| `model_unavailable` | An index exists and this binary can read it, but the embedding model is not cached and could not be downloaded | Seed the cache: `yidam model fetch --from <dir>` (see [the model cache](configuration.md#index-cache_dir)) |

The distinction is why the field exists. Both answer keyword-degraded. Being told to build an
index you already built is the kind of advice that costs an afternoon. Note the precedence. A
binary without `vector-read` on a corpus with *no* index reports `no_index`, not `no_vector_support`. Indexing is
the repair under either build, so the reason names the nearer cause.

`remote_unavailable` and `model_unavailable` are different in kind from the other three. It is
worth knowing which you are looking at. Those three are properties of a deployment: they are
true when the server starts and stay true for its lifetime. The last two describe a **call**, so a
server may report one on one request and nothing on the next. A server retries a failed model
load on every search. A cache you seed while it runs is read without a restart. A client that caches the first
`degraded_reason` it sees will be wrong about the second question it asks.

It is also one value for every remote failure, deliberately. A 403 and a 503 need different
things done about them. But a client branching on this field is deciding one thing: whether to
trust the ranking. The answer is the same for both. Which one it was is in the human-readable
message beside it.

`yidam index status` says whether an index exists and how stale it is.

**`origin`, on every result and on every `get_node`.** Once a dependency is installed with
`tonpa`, `retrieve` spans it. Results carry `id` and `origin`: the package name for a
foreign node, `null` for a local one. It is `null` rather than absent. A client testing the key
never has to distinguish "local" from "an older server that never said." A foreign id is qualified
as `pkg::class/name`, and `get_node` accepts that form and answers with `origin` either way.

**Both arms span dependencies.** `yidam embed` and `yidam index build` put each installed
dependency's nodes in the local index, in `.yidam/index/tonpa.arrow`. An indexed `retrieve`
ranks them with this corpus's and fuses each with its keyword row. A dependency installed
since the last build answers on the keyword arm alone until the index is rebuilt. A remote
index holds no dependency rows, because `index push` sends this corpus's alone.
`[index] merge_imported_index = false` in `tonpa.toml` keeps the local index to this corpus.
[sharing-derivations.md](sharing-derivations.md#what-changes-once-a-dependency-is-installed)
has the detail.

**`id` is on both arms, and used not to be.** This paragraph read "carrying neither `id` nor
`origin`" and stated the two absences as one fact. They are not one fact. A local node has an id
under either arm, and the vector path simply did not emit it. So `retrieve` found nodes and
`get_node` could not be handed them. That was on the arm a corpus gets *for having built an
index*. The degraded keyword path was the followable one. Fixed in #425. The vector arm resolves
each row through the same `find_node` that `get_node` resolves with. An id it hands back is
therefore an id that fetches, by construction. A dependency's row is resolved against that
package's nodes, never by path against this corpus's. A local node of the same name cannot
answer for it. An id is `null` rather than absent for a row that resolves to no node. That is
a catalog source, or an index built before a file moved.

**An agent reading a foreign node is reading someone else's claim.** It is evidence to consult,
not a commitment this repository has made — and it may never be an edge target. `neighbors`
refuses a qualified id for exactly that reason rather than pretending the node is missing.
[sharing-derivations.md](sharing-derivations.md) is the document on what a cross-corpus citation
is and is not. An agent working a composed corpus should have read it.

---

## 5. When it answers nothing

In rough order of likelihood.

**The working directory.** This one now announces itself: started outside a corpus, the server
refuses rather than connecting. If your client reports that the server failed to start, read its
stderr. The refusal names the directory it landed in and the repair.

It used to connect. The banner said `domain "nowhere", 0 node(s)`, and `list_nodes` answered
`{"nodes": []}`. From the client side that was indistinguishable from a corpus that was simply
empty. So this entry was advice about reading a node count carefully. It is now a startup failure.
Name the directory with `--root`, or use the [plugin](#claude-code-as-a-plugin), which asks at
install time.

**The corpus was never built out.** A repository that has been bootstrapped but not written into
has `.yidam/` and no nodes in it. That is a legitimate empty corpus and it *is* served, because
the startup check tests `.yidam/`, not content. So `0 node(s)` on a connection that came up means
this, not the case above. `yidam status` in the repository confirms it.

**`retrieve` finds nothing and `list_nodes` finds plenty.** Almost always `degraded: true`
plus a query phrased in words the corpus does not use — keyword search matches terms, not
meanings. Try the corpus's own vocabulary, or read `degraded_reason` and do what it says.
`covers` names the word of your question that the corpus has no name for.

**`query` or `pack` finds nothing.** Read `absence` rather than guessing. It says whether the
class is declared and empty. It says whether the class has instances that all fail the predicate,
and what values they do carry. It says whether the relationship is one the ontology promises and
no instance has written. And it says whether the edges are there and land somewhere else. Each has
a different repair, and only the first and third mean the corpus is genuinely quiet on the
subject.

**The client sees garbled frames.** Something is folding stderr into stdout. The banner is
not protocol.

---

## Reference

| For | See |
|---|---|
| The frozen tool contract — names, schemas, response shapes | [rfcs/0005-mcp-tool-contract.md](rfcs/0005-mcp-tool-contract.md) |
| The machine-readable freeze every server is tested against | [`yidam/sdks/parity/mcp/tools.json`](../yidam/sdks/parity/mcp/tools.json) |
| Which document each contract version names, and how to bump one | [`yidam/sdks/parity/mcp/CONTRACT_SHA`](../yidam/sdks/parity/mcp/CONTRACT_SHA) |
| Dependencies, `origin`, and what a cross-corpus citation is | [sharing-derivations.md](sharing-derivations.md) |
| The index the non-degraded `retrieve` runs on | [domain-computer.md](domain-computer.md) |
| Getting a corpus to serve in the first place | [quickstart.md](quickstart.md) |
