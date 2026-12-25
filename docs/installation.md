# Installing yidam

The `yidam` binary is the whole toolchain. There is no daemon, no service, and nothing to
configure before the first run — a derived repository records which yidam governs it in its
own `.yidam.toml`, and the binary reads that.

Six channels serve the same artifact. Each one is exercised weekly and after every CLI release by
[`install-channels.yml`](https://github.com/goedelsoup/yidam/blob/main/.github/workflows/install-channels.yml),
which runs the lines below verbatim in a container holding only the tools the line claims to
need and asserts that `yidam --version` answers with the latest release. A channel that stops
working turns that job red, so a line documented here is a line somebody checked this week.

## The install script

```sh
curl -fsSL https://raw.githubusercontent.com/goedelsoup/yidam/main/install.sh | sh
```

Resolves the newest `cli/v*` release for your platform, downloads the tarball **and its
`.sha256`**, verifies it, and installs to `~/.local/bin`. If neither `shasum` nor `sha256sum`
is present it refuses the install rather than trusting an unverified download — that is a
deliberate failure, not a fallback. It warns if the install directory is not on your `PATH`.

On Linux it also reads your glibc version. With glibc 2.39 or newer you get the default build.
With glibc 2.35 to 2.38 you get the keyword build, which leaves `vector-read` out, and the
script says so. Below 2.35 it refuses and names the floor. A host whose C library is not glibc
is not checked, and gets the default build.

| Variable | Effect |
|---|---|
| `YIDAM_BIN_DIR` | Install somewhere other than `~/.local/bin` |
| `YIDAM_VERSION` | Install a specific tag instead of the latest — e.g. `cli/v0.4.0` |
| `YIDAM_REPO` | Resolve releases from a fork instead of `goedelsoup/yidam` |
| `GITHUB_TOKEN` | Optional. Raises the rate limit on the release lookup — see below |
| `YIDAM_API` | Point the release lookup at a GitHub Enterprise host |

**If the install fails with a rate-limit error.** The script asks the GitHub API which
release is newest. That call is anonymous. GitHub allows 60 anonymous calls an hour, per IP
address. Behind a shared address, that allowance belongs to everyone on it. So the call can
be refused with HTTP 403. The script tells you when this has happened, and when the limit
resets. Set `GITHUB_TOKEN` to any token you hold, and the limit rises. Or set
`YIDAM_VERSION` to a tag, and the lookup is skipped.

## Homebrew

```sh
brew install goedelsoup/tap/yidam
```

macOS and Linux. The formula is rendered from the release's own checksums by the release
workflow, so the tap cannot lag a published version, and `brew upgrade` carries yidam along
with everything else.

**On Linux, the formula needs glibc 2.39.** It installs the default build, whatever your glibc.
On glibc 2.35 to 2.38, use [the install script](#the-install-script) instead.

## mise

```sh
mise use -g "github:goedelsoup/yidam[version_prefix=cli/v]@latest"
```

The [`github:` backend](https://mise.jdx.dev/dev-tools/backends/github.html) downloads the
same release tarball the script does, verifies the published `.sha256`, and resolves the
binary inside the extracted directory. `-g` installs it globally; drop it to pin yidam in one
project's `mise.toml`. Either way the line writes:

```toml
[tools]
"github:goedelsoup/yidam" = { version = "latest", version_prefix = "cli/v" }
```

**`version_prefix` is load-bearing**, and leaving it out does not get you a slightly wrong
version — it fails outright. This repository publishes four layers onto one release list
(see [versioning](versioning.md)), so a resolver that does not filter by tag prefix asks the
repository-wide question:

| Without `version_prefix` | What happens |
|---|---|
| `github:goedelsoup/yidam@latest` | resolves `editor/v*` — `No matching asset found for platform`, because that release ships only a `.vsix` |
| `github:goedelsoup/yidam@0.6.0` | 404 on `releases/tags/goedelsoup/yidam@0.6.0` |

Not `ubi:`. mise 2026.7.0 warns that backend is deprecated and removed in 2027.1.0.

`tag_regex` is **not** a `github:` backend option — mise accepts it in silence and then fails
exactly as the table above does. `version_prefix` is the one that works.

**On Linux, this line needs glibc 2.39.** The backend chooses an asset by name, and prefers the
shorter one. So it always takes the default build over the `-keyword` one. On glibc 2.35 to 2.38,
use [the install script](#the-install-script). In a derived repository, `mise run yidam-build`
picks the keyword build for you.

## cargo-binstall

```sh
cargo binstall yidam
```

Fetches the same prebuilt artifact the script does — it does not compile. Useful when cargo is
already on hand and you would rather not add another package manager.

**On Linux, binstall needs glibc 2.39.** It names the asset by target alone, so it fetches the
default build. On glibc 2.35 to 2.38, use [the install script](#the-install-script) instead.

## Claude Desktop, as a bundle

Not a channel that installs a binary you run — it installs one Claude Desktop runs, without a
terminal anywhere in the process. Download the `.mcpb` for your machine from the
[latest release](https://github.com/goedelsoup/yidam/releases) and drag it onto the Extensions
pane. On Windows, take the one named `x86_64-pc-windows-msvc-keyword`. On a Mac you can also run:

```sh
open yidam-0.36.0-aarch64-apple-darwin.mcpb    # Apple silicon
open yidam-0.36.0-x86_64-apple-darwin.mcpb     # Intel
```

The bundle is a zip holding a manifest and the light `yidam` build, and the installer asks
which repository to serve — so nothing lands on your `PATH` and no client configuration is
written by hand. There is no Linux bundle, because Claude Desktop does not run there. The
Windows bundle is new in `cli/v0.36.0` and carries the [keyword build](#windows).

It gives you the MCP server and nothing else. If you want to *run* `yidam` — `lint`, `status`,
`propose` — you want one of the channels above as well. [Connecting an
agent](mcp-server.md#claude-desktop-as-a-bundle) has the rest.

## Windows

From `cli/v0.36.0`, each release carries a Windows build for x86-64. It comes in two files:

- An `.mcpb`, the [Claude Desktop bundle](#claude-desktop-as-a-bundle).
- A `.zip` that holds `yidam.exe`. Unpack it and put its directory on your `PATH`.

Both names end in `x86_64-pc-windows-msvc-keyword`. Both are on the [releases page](https://github.com/goedelsoup/yidam/releases), each with a
`.sha256`. The binaries are not signed, so Windows may warn before it runs one.

This is the **keyword build**: the default set without `vector-read`. It cannot build an index, and
`retrieve` matches words only. [Below](#check-which-build-you-have) says what else that changes.
You also need [Git for Windows](https://gitforwindows.org).

The install script, Homebrew, mise and binstall do not serve Windows. Nor do these work there:

- **The vendored mise tasks written in shell**, such as `yidam-build` and `yidam-vendor-update`.
  mise hands a task to `cmd` on Windows. The one-line tasks, such as `graph-check` and `status`, run.
- **A capability that runs `sh`**, until `sh` is on your `PATH`. Git for Windows ships one in its
  `usr\bin` directory.
- **The agent hooks**, which also run through `sh`. No hook has been tried on Windows.

For those, use [WSL](https://learn.microsoft.com/windows/wsl/) and install the Linux build in it.

**Two things are untested**: installing the bundle in Claude Desktop on Windows, and running under
WSL. CI starts the bundled binary on Windows and opens an MCP session with it.

Four protections are weaker than on macOS and Linux:

- A signing key is written with its directory's permissions, not as readable by you alone.
- A network command that times out can leave a `git` helper process running for a while.
- The vault checks less closely that a draft was not swapped while it was being read.
- An interrupted run's scratch files are kept for a day, even when no process is using them.

## Claude Code, as a plugin

The Claude Code plugin registers the MCP server and adds the skills. It carries no binary, so
it needs `yidam` installed from one of the channels above. The two install lines are in
[Connecting an agent](mcp-server.md#claude-code-as-a-plugin). The plugin comes from the latest CLI
release, so keep the binary current with it.

## From source

```sh
cargo install --git https://github.com/goedelsoup/yidam --tag cli/v0.36.0 --locked yidam
```

The default build needs **only a Rust toolchain**. It needs no system C library. It needs no
ONNX Runtime install on any target but Intel macOS ([below](#check-which-build-you-have)).

`--locked` builds from the lock file the tag committed, which is what makes this the same binary
the release was built from. Without it cargo re-resolves every dependency and you get something
that merely resembles it.

`yidam` is also on [crates.io](https://crates.io/crates/yidam), so `cargo install yidam` works
— but it re-resolves dependencies the same way, and pinning the tag is the reproducible form.

**MSRV is Rust 1.89**, which is the toolchain this repository pins. It read 1.85 here and in
`Cargo.toml` while every gate built 1.88 and nothing compiled the floor — an unverified promise
rather than a lower one — so #463 raised it to the pin, where every build verifies it. The pin
and the floor then moved to 1.89 together, in #991.

## Verify the install

```console
$ yidam --version
yidam <version> (<commit>) [reports vector-read index export-graph tonpa serve-http vault-s3 s3-vectors catalog-fetch pdf-text github-app]
```

Three facts, and the third is the one that matters: the version, the commit it was built from,
and **the features compiled into it**. The version and commit are redacted; yours are whatever
you installed. The feature list is not an example. It is the default set, which is what every
released artifact carries except the keyword build. That one lists everything but
`vector-read`. A command that is absent from a build is absent because
of that list, so it is printed on every `--version` rather than left to be discovered when a
subcommand reports `unrecognized subcommand`.

Inside a derived repository, [`yidam doctor`](troubleshooting.md) is the fuller check — it
answers whether the running binary is the one the repository pins, whether `.yidam/bin` is
ahead on `PATH`, and how stale the vendored prelude is.

## Check which build you have

The binary is partitioned by cargo feature so the common case stays cheap to install. Released
artifacts — the script, the tap, binstall — carry the **default** set. The one exception is the
keyword build for Linux and [Windows](#windows), below.

| Feature | Adds | Build cost |
|---|---|---|
| `reports` *(default)* | Every pure-Rust command: reports, gates, queries, `clone`, `overlay`, `serve --mcp`, `serve --lsp`, export to graphml/llms | None |
| `tonpa` *(default)* | Bundle dependency manager — `tonpa add`, `verify`, `update` | reqwest (rustls) + tokio; vendored C, no system library |
| `vector-read` *(default)* | `index build`, and makes `serve --mcp`'s `retrieve` fuse vector and keyword rankings | fastembed and ONNX Runtime. **+78 packages, +32.6 MB** — the largest cost in the default set. On an Intel Mac the runtime is loaded at run time rather than linked (see below) |
| `index` | An alias for `vector-read`, kept so existing `--features index` installs still build | Same as `vector-read` |
| `export-sqlite` | `export --format sqlite` | Bundled SQLite + sqlite-vec, compiled from C |
| `vault-s3` *(default)* | The `s3://` transport for `yidam vault`. The rest of the vault — addressing, cache, `file://` — is ungated | reqwest (rustls) + tokio |
| `s3-vectors` *(default)* | The S3 Vectors transport — `index push`, and answering `retrieve` out of a vector bucket instead of a local index. Everything that decides *what* would be sent is ungated | **+0 packages**; reqwest and tokio are already here for `vault-s3` |
| `export-graph` *(default)* | `export --format rdf` | Pure Rust |
| `serve-http` *(default)* | `serve --mcp --http` — MCP over a URL, the transport every remote agent platform needs | hyper 1.x server features. **+1 package** (`httpdate`); hyper is already here for reqwest |
| `catalog-fetch` *(default)* | `catalog fetch` against a `url` or `url_template` location. The `kind: file` path — and everything that decides *what* would be fetched — is ungated | **+0 packages**; reqwest and tokio are already here for `tonpa` and `vault-s3` |
| `pdf-text` *(default)* | `catalog extract` taking a text reading of a PDF artifact. Lint compares a quotation with a recorded reading in every build | **+35 packages, +1.4 MB**, all pure Rust |
| `github-app` *(default)* | `cluster land --git-auth github-app` — the lander mints a short-lived GitHub App installation token instead of pushing with a deploy key. Every check on the remote, the API URL and the flags is ungated | **+0 packages**; `ring` and `base64` are already here through reqwest's rustls |
| `calculators-gluon` | The typed calculator arm (RFC-0042) — a calculator whose entry point is typechecked `Corpus -> Computed`, so the executor can decline it before it runs. Declared as `run = { gluon = "…" }`; a build without it parses the declaration and declines the step by name | **+71 packages, +6.8 MB.** The largest cost in this table, and the reason this one is not in the default set |
| `source-transforms` | A source pack's `describe` and `extract` transforms (RFC-0048), run in the calculator arm's closed prelude over a JSON, XML or CSV response the host parses. Implies `calculators-gluon`. A build without it checks the rest of a pack, drafts an entry from the pack's templates and names the fields it could not fill | **+3 packages, +0.12 MB** over `calculators-gluon` |
| `symbol-pins` | Symbol-grained staleness of a pinned read (RFC-0051 §4.1): a catalog pin naming a `symbol` in a Rust, Python or TypeScript file comes due when that item changes, not when anything in its file does. A build without it reads every pin at file grain and says so on the clock line, which can only report more reads due | **+6 packages, +4.6 MB**, all MIT. tree-sitter and three grammars, each compiled from C at build time; the grammar tables are most of the size |
| `full` | All of the above | |

Two things follow from that table that are easy to get backwards.

**Deriving a repository does not need `full`.** `clone`, `overlay`, `tonpa`, both `serve`
transports, every report and every gate are in the default set. A `--no-default-features`
binary still serves MCP; what it does not serve is *semantic* retrieval, and it says so on every
call rather than silently returning keyword results as though they were embeddings.

**Reading an index and building one are the same build.** Building one used to need
`--features index`, which added LanceDB and needed protoc 31. Nothing ever read the LanceDB
table, so it was removed, and `index build` now writes the `corpus.arrow` every reader decodes.
Measured against this repository's lockfile with `cargo tree`: without `vector-read` the default
set resolves 215 packages, with it 293, and the old `index` set resolved 616.

**`vector-read` is a default even though it more than doubles the binary** (23 MB to 56 MB on
aarch64 macOS), because an install that cannot build or read an index cannot do the retrieval
the rest of the toolchain is built to feed. fastembed is taken without its OpenSSL and image
defaults, and ONNX Runtime arrives as a prebuilt static library on every released target but
one: `ort` publishes none for **Intel macOS**, so there yidam loads `libonnxruntime.dylib`
(1.24 or newer) when a command first needs a model. `brew install onnxruntime` provides it, or
point `ORT_DYLIB_PATH` at one. Every command that does not embed runs without it. Whether you
have semantic retrieval is on `yidam --version` and in `yidam doctor`.

**The default Linux release binaries need glibc 2.39 or newer.** ONNX Runtime's prebuilt
requires it. That covers Debian 13 and Ubuntu 24.04. Debian 12, Ubuntu 22.04 and RHEL 9 are
older. For those, each release also carries a **keyword build** of both Linux targets, named
`yidam-<version>-<target>-keyword.tar.gz`. It needs glibc 2.35, and the install script picks it
for you. It is the default set without `vector-read`, so it lacks three things:

- `index build` and `index push` are not in it.
- `retrieve` over MCP is keyword-only, from a local index or a vector bucket alike, and says so.
- A query's vector anchor falls back to keyword matching in the same way.

Everything else in the default set is there. Two channels read your glibc and pick between the
builds: the install script, and `mise run yidam-build` in a derived repository. Homebrew, mise's
`github:` backend and binstall cannot ask a host its glibc version. They fetch the default build
only, so each needs glibc 2.39. On glibc 2.35 to 2.38, use the install script or `yidam-build`.
Below glibc 2.35, build from source with the first command below.

A derived repository's `[tools]` block has the same limit. Its `github:` entry makes `mise install`
fetch the default build, even on glibc 2.35 to 2.38. That copy cannot load there, but nothing
reaches it. `yidam-build` puts the keyword build in `.yidam/bin`, which comes before mise's tools
on PATH. That holds under `mise run`, `mise exec`, a `mise activate` shell and the editor
extension. A mise shim is the exception: it runs the `[tools]` copy, as `mise which yidam` reports.
If your shell or IDE puts mise's shims on PATH, put the repository's `.yidam/bin` ahead of them.

When `yidam-build` compiles on a Linux host below glibc 2.39, it builds that same keyword set. It
says so. A repository whose `[build] features` asks for `vector-read`, or for `index` or `full`,
gets a warning instead. It is compiled as asked, and the link may fail.

**`tonpa` is a default even though it costs an HTTP stack**, because it is the only feature
whose absence broke an instruction rather than removing a capability. Without it
`yidam tonpa add …` answered `unrecognized subcommand`, and inside a script with output
redirected that is indistinguishable from success.

To build a different set from source:

```sh
# The default set less the embedding model: no ONNX Runtime, keyword retrieval only.
cargo install --git https://github.com/goedelsoup/yidam --tag cli/v0.36.0 --locked \
  --no-default-features \
  --features reports,tonpa,vault-s3,s3-vectors,export-graph,serve-http,catalog-fetch,pdf-text,github-app \
  yidam

# Everything, including the SQLite export and the gluon calculators.
cargo install --git https://github.com/goedelsoup/yidam --tag cli/v0.36.0 --locked \
  --features full yidam
```

`--features full` requires a C toolchain on the build machine. That is the
maintainer's build — see [Contributing](contributing.md), where `mise install` provisions all
of it.

## Upgrade

Whichever channel installed it:

```sh
brew upgrade yidam                # tap
cargo binstall yidam              # binstall — re-run, it replaces
curl -fsSL …/install.sh | sh      # script — re-run, it overwrites
```

A derived repository pins a template commit, not a CLI version, so upgrading the binary does
not by itself change what any repository inherits. `mise run yidam-vendor-update` is the
separate act that adopts a newer prelude; see [Versioning and releases](versioning.md) for why
those are different layers with different lifetimes.

## Uninstall

```sh
rm ~/.local/bin/yidam             # script (or "$YIDAM_BIN_DIR/yidam")
brew uninstall yidam              # tap
cargo uninstall yidam             # cargo install / binstall
```

Nothing is installed outside that binary. A derived repository's `.yidam/` is its own content
and is unaffected.
