# RFC-0104 — A running server announces itself to its own user (`serve --list`)

- **Status:** Accepted
- **Surface:** `path yidam/cli/src/cmd/serve/announce.rs`
- **Track:** I87
- **Relates to:**
  - #423, which gave `serve --mcp` an HTTP transport. This RFC adds nothing to what that
    transport answers except one response header (§3).
  - RFC-0005 (the MCP tool contract). No tool, argument, result key or refusal code changes.
    The contract's `transport` section says that response headers are not declared, and §3
    relies on that sentence.
  - RFC-0092 §2.4 and RFC-0100, which decline a registry of the corpora on a machine. §6 says
    why this is not one.
  - RFC-0029 (the write tier) and #939, which draw the line between a loopback bind and any
    other. §4 reuses that line for the default.
  - #2780, which made `serve --http` stop on a signal. §2.2 withdraws at the moment that
    change calls "told".
  - RFC-0099 D1 (tiers). Every name here ships `experimental`.
- **Versioning layers touched:**
  - **CLI.** Minor. Three flags on `serve`, one config key and two environment variables.
  - **MCP contract.** None.
  - **Reports.** Three fields for `serve`: `directory`, `servers` and `not_running`.
  - **Bundle format, lock, prelude, SDKs, class schema.** None.
  - **The bump.** A CLI minor at the next release.
- **Downstream reference case:** the viewer in `goedelsoup/mandala` under `web/`. Its hub
  shows a server it started itself, or one a person typed the URL of, and no other.

## Summary

A `yidam serve --mcp --http` started by hand is known to the terminal that started it and to
nothing else. Another program run by the same person cannot ask which servers are up or which
corpus each one serves.

This RFC lets an HTTP server write one small file about itself, where only its own user can
read it, once it is ready to answer. It removes the file when it is told to stop. A new
`yidam serve --list` reads those files, asks each server whether it is still there, and prints
what it found, as text or as JSON.

Announcing is optional per server and per corpus. No token, and nothing a token can be derived
from, is written. Nothing is broadcast, and no socket is added.

## Problem

The facts a client needs are printed once, to stderr, by the server.
`serve` in [`http.rs`](../../yidam/cli/src/cmd/serve/http.rs) logs the address the socket got
and, after the load, the line `yidam MCP over HTTP on http://{bound}/mcp`. The comment beside
the first of them says who it is for: *"a supervisor reads the port here"*. A program that did
not start the process has no stderr to read.

The mandala hub shows what that costs. Its `hub/sources.mjs` picks a free port, starts the
server as a child, and keeps the port and a token in memory. For any other server its README
says: *"A server that is already running can be added from the first page by its URL."* A
person copies a URL from one window into another.

What the operating system offers does not fill the gap. `ps` shows that a `yidam` process
exists, and `lsof` shows a port. Neither says which corpus is served, whether a token is
required, or which contract the binary speaks. `--port 0` makes the port unknowable in
advance by design.

`/healthz` cannot identify a server either. `probe_answer` in the same file answers the four bytes
`live` and a newline for every server. A client that finds a port cannot tell which server
holds it, or whether it is the one it met a minute ago.

## Proposal

### 1. What is written, and where

One JSON file per running server, named `<instance>.json`:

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
  "contract": "0.67.0",
  "corpora": [
    { "root": "/Users/ada/corpora/cloud-inventory", "domain": "cloud inventory", "bundle": null }
  ]
}
```

- `instance` is 128 random bits, made for this run. It is not derived from the token, the
  pid or the clock.
- `endpoint` is a URL a program on this machine can connect to. For a bind of `0.0.0.0` or
  `::` it names the loopback address of that family, and `bind` keeps what was asked for.
- `auth` is `none`, `token` or `oauth`. That is the whole of what is said about
  authentication. The token, its digest, the path given to `--token-file`, the OAuth file,
  the process's arguments and its environment are never written.
- `corpora` is a list with one entry. RFC-0092 §3 proposes a server with several roots, and
  a list now saves a format change then.
- `domain` is the handshake's `corpus.domain`, the same string.
- Only facts that hold for the whole run are written. The commit, the node count and the
  tools served can change at a reload. A reader takes those from the MCP handshake.

The directory is per user:

| Platform | Directory | What keeps other users out |
|---|---|---|
| Linux | `$XDG_RUNTIME_DIR/yidam/serve/`, else `$XDG_STATE_HOME/yidam/serve/`, else `~/.local/state/yidam/serve/` | Mode `0700` on the directory and `0600` on each file |
| macOS | `~/Library/Application Support/yidam/serve/` | The same modes |
| Windows | `%LOCALAPPDATA%\yidam\serve\` | The profile directory's own access list, which yidam neither sets nor checks |

`YIDAM_ANNOUNCE_DIR` names another directory, for a test and for a person who wants one.
None of these is inside a checkout, so a derived repository cannot commit one.

On Linux and macOS the writer creates the directory with mode `0700`. The writer and the
reader both refuse a directory that another user owns, or that group or others can enter. The
reader skips a file that another user owns. A refusal is one line on stderr naming the path
and the mode. On Windows this RFC promises less, and the table says so.

### 2. When

#### 2.1 Announce

The file is written just before `serve` logs the address line: the socket is bound and the
corpus has loaded. Whoever waits for that line then finds the file. Before that moment the server would refuse a call as `loading`, so
there is nothing yet to connect to. The file is written under a temporary name and renamed,
so a reader never sees half of one.

A server that fails to announce still serves. It logs one line saying why. The directory may
be missing or read-only, as in a container, and that is no reason to refuse a corpus.

A starting server also removes any other file that names its own address and port. It holds
that port, so whatever wrote the other file is gone.

#### 2.2 Withdraw

The file is removed when the server is told to stop, before it drains the calls in progress.
From that moment `/readyz` and new calls are refused `stopping`, and a client told that the
server is running would be told something false.

A server ended by `SIGKILL`, a panic or a power cut removes nothing. §3 is for that case.

### 3. Reading

`yidam serve --list` reads the directory. It asks no transport flag and serves nothing.
`--format json` gives the same answer for a program, on the pattern of every other command.

For each file the reader sends one `GET /healthz` to the announced address, with a short
timeout. `/healthz` gains one response header, `Yidam-Instance`, carrying the server's
`instance`. Its body and status do not change. The verdict has four values:

| `state` | What the reader saw | What it does |
|---|---|---|
| `running` | An answer whose `Yidam-Instance` is the file's | Reports it |
| `stale` | The connection was refused, or the answer named another instance or none | Reports it apart from the running ones, and removes the file |
| `unanswered` | No answer inside the timeout, or the address could not be reached | Reports it as unknown, and leaves the file |
| `unread` | A file with a newer `format`, or one that does not parse | Reports its path, and leaves the file |

The pid is reported and never used as proof. A pid can be reused by an unrelated process, and
a port by another server. The header answers both, and it needs no per-platform process call.

The JSON is a report in the envelope every `--format json` shares. It adds the directory and
two lists, and each entry is the file's keys plus `state`:

```json
{
  "format_version": "1",
  "yidam": { "version": "0.37.0", "commit": "…", "features": ["…"] },
  "root": "/Users/ada",
  "directory": "/run/user/1000/yidam/serve",
  "servers": [{ "state": "running", "instance": "5f0c…", "endpoint": "http://127.0.0.1:8787/mcp", "…": "…" }],
  "not_running": [{ "state": "stale", "removed": true, "instance": "9a1e…", "pid": 40112, "…": "…" }]
}
```

The envelope's `root` is where the command stood, since this report is about a machine and
not a repository. `report.schema.json` declares every field for `serve`, and
`serve_announce.rs` holds the command to it.

A program that wants running servers reads `servers` and nothing else. The command is the
supported reader. The directory and the file are documented, and a program that reads them
directly takes on the checks of §1 and §3 itself.

### 4. The default, and turning it off

| Setting | Effect |
|---|---|
| nothing | Announce when the bind is loopback. Do not announce on any other bind. |
| `--no-announce` | This server does not announce. |
| `--announce` | This server announces whatever its bind. |
| `YIDAM_SERVE_ANNOUNCE=0` | No server this person starts announces, unless `--announce` is passed. `1` is the reverse. |
| `[serve] announce = false` in `.yidam/config.toml` | No server of this corpus announces, unless a row above says otherwise. |
| `[serve] announce = true` | Every HTTP server of this corpus announces, unless a row above says otherwise. |

A server that does not announce writes nothing, adds no header and behaves as it does today.

The default is on for loopback. Two things in the tree pulled in opposite directions, and the
first was judged the stronger.

- **For on.** `is_loopback` in [`serve/mod.rs`](../../yidam/cli/src/cmd/serve/mod.rs) already
  separates *this machine* from everything else, and a loopback server is the one a person
  starts by hand. The file tells its reader nothing that person's own `ps` and stderr did not.
  The feature exists for the server nobody thought to configure, and an opt-in does not reach it.
- **For off.** `[serve] record` and `[due]` default to off, on the stated ground that the
  corpus declares and nothing is compiled in. An announcement is the first thing `serve` would
  write outside a checkout without being asked.

Off for any other bind follows from how `serve` treats one today. It runs the publication
check, and warns when it authenticates nobody, because another machine reads what is served. Such a
server is usually a deployment, often process 1 in a container, where no viewer runs and the
home directory may not be writable.

### 5. Which servers announce

| Server | Announces | Why |
|---|---|---|
| `serve --mcp --http` on a checkout | By §4 | The case this is for |
| `serve --mcp --http --bundle` | By §4, with `root: null` and `bundle` naming what was passed | Its root is a scratch directory that means nothing to a reader |
| `serve --mcp` over stdio | Never | It has no endpoint. The process that spawned it holds its only door. |
| `serve --lsp` | Never | The same |

### 6. Why this is not a registry

RFC-0092 §2.4 says: *"There is no tool that lists the corpora on a machine, and no file that
records them."* That sentence is about what a session may reach. It stays true.

An announcement records a process, and ends with it. No yidam command resolves a root, a
dependency or a `corpus` argument from one. No MCP tool reads the directory, so a remote
caller learns nothing about the machine. A corpus that no server is serving appears nowhere.

## What this does not touch

- The MCP contract. `mcp-contract.json` is not edited.
- The viewer in mandala. It can read `serve --list --format json` in a change of its own.
- mDNS, a broadcast, a listening socket, or a daemon that watches servers.
- Starting or stopping a server. `--list` reads and removes dead files, and nothing else.
- Servers another user runs. They are not visible, by design.

## Migration & compatibility

A server on loopback begins writing one file outside its checkout. An upgrade note says so and
names both ways to turn it off. Nothing a derived repository commits changes. The three flags
and the key ship `experimental`, so the file's shape may still move in a minor with a note.

A health probe that reads the body of `/healthz` sees what it saw before.

## Alternatives considered

- **Probe a port range.** It finds only servers on expected ports, and `--port 0` defeats it.
  It also sends requests to whatever else listens there.
- **Read `ps` and `lsof`.** Different on each platform. Neither names the corpus when `--root`
  was not passed, and neither says whether a token is required.
- **mDNS or a broadcast.** It reaches other machines and other users, which is what the
  request rules out.
- **One shared file listing every server.** Two servers starting together need a lock, and a
  killed server leaves a file half-true. One file each needs neither.
- **A pid check for staleness.** It needs a process call per platform, and the crate has no
  dependency for one. A reused pid passes it. The header in §3 is one mechanism everywhere.
- **A file inside the checkout, under a git-ignored path.** A reader would have to know every
  checkout first, which is the question being asked. A `--bundle` server has no checkout.
- **A new top-level command.** `serve --list` keeps the name beside the thing it lists and
  adds no command before 1.0. The cost is a flag on `serve` that serves nothing.

## Open questions

Decided 2026-12-28, when this was accepted:

1. **The default** is on for loopback and off for any other bind, as §4 has it.
2. **A switch for the whole machine** is built, as `YIDAM_SERVE_ANNOUNCE`. The test suite needed
   it: every server a test starts would otherwise announce.
3. **The list's JSON is in `report.schema.json`.** The tree decided it: a gate refuses a
   `--format json` whose fields no contract declares. One consequence was not intended. A
   report field takes the tier of its command, and `serve` is stable, so these fields are
   stable while the flag that prints them is experimental.

Still open:

1. **Whether `--list` removes a stale file**, or only reports it and leaves removal to a
   `--prune`. It removes, because a file proven dead is of no use to anyone.
2. **Windows.** Whether to set an access list on the directory, or keep to the profile's.
3. **`auth: "oauth"`.** Whether to add the resource and issuer, which the banner prints. They
   would let a client begin the OAuth flow without asking the server first.
4. **The owner check.** `std` has no `getuid`, so the implementation reads its own uid off a
   file it creates in the temporary directory. A dependency that asks the system would be plainer.
