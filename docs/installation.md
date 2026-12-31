# Installing yidam

Choose an installation method for your system. Both CLI builds support the [quickstart](quickstart.md).
The default build includes semantic search. The keyword build searches by words and cannot build a vector index.

| System or task | Installation method |
|---|---|
| macOS | [Homebrew](#homebrew) or [install script](#the-install-script) |
| Linux with glibc 2.39 or newer | [Install script](#the-install-script), [Homebrew](#homebrew), [mise](#mise) or [cargo-binstall](#cargo-binstall) |
| Linux with glibc 2.35–2.38 | [Install script](#the-install-script) for the keyword build |
| Linux with glibc below 2.35 | [Build from source without `vector-read`](#build-from-source-without-vector-read) |
| Windows x86-64 | [Windows ZIP and Git for Windows](#windows) for the keyword build |
| Claude Desktop only | [Desktop bundle](#claude-desktop-as-a-bundle) on macOS or Windows |

After installing the CLI, [verify your build](#verify-the-install).
The Desktop bundle installs a server for Claude Desktop only.

## The install script

```sh
curl -fsSL https://raw.githubusercontent.com/rigpai/yidam/main/install.sh | sh
```

The script downloads the latest CLI release for your platform and verifies its checksum.
It requires `shasum` or `sha256sum`. It installs to `~/.local/bin` and warns if that directory is missing from `PATH`.

On Linux, the script checks glibc. It selects the default build from 2.39 and the keyword build for 2.35–2.38.
Below 2.35, it stops. On systems using another C library, it downloads the default build without checking compatibility.

| Variable | Effect |
|---|---|
| `YIDAM_BIN_DIR` | Install somewhere other than `~/.local/bin` |
| `YIDAM_VERSION` | Install a specific tag instead of the latest — e.g. `cli/v0.4.0` |
| `YIDAM_REPO` | Resolve releases from a fork instead of `rigpai/yidam` |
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
brew install rigpai/tap/yidam
```

Use `brew upgrade yidam` to update the CLI on macOS or Linux.
If it stops with `Refusing to load formula`, [name the new tap once](upgrading.md#cliv0390).

**On Linux, the formula needs glibc 2.39.** It installs the default build, whatever your glibc.
On glibc 2.35 to 2.38, use [the install script](#the-install-script) instead.

## mise

```sh
mise use -g "github:rigpai/yidam[version_prefix=cli/v]@latest"
```

The [mise GitHub backend](https://mise.jdx.dev/dev-tools/backends/github.html) downloads the default build and verifies its checksum.
Use `-g` for a global installation. Omit it to add yidam to the project’s `mise.toml`.

```toml
[tools]
"github:rigpai/yidam" = { version = "latest", version_prefix = "cli/v" }
```

Keep `version_prefix=cli/v`. The [release list](versioning.md) includes several products.
Without the prefix, mise can select an editor release instead of the CLI.

| Without `version_prefix` | What happens |
|---|---|
| `github:rigpai/yidam@latest` | An `editor/v*` release contains only a `.vsix` file, so mise reports `No matching asset found for platform` |
| `github:rigpai/yidam@0.6.0` | 404 on `releases/tags/rigpai/yidam@0.6.0` |

Use the `github:` backend with `version_prefix`. It ignores `tag_regex`.

**On Linux, this line needs glibc 2.39.** The backend chooses an asset by name, and prefers the
shorter one. So it always takes the default build over the `-keyword` one. On glibc 2.35 to 2.38,
use [the install script](#the-install-script). In a derived repository, `mise run yidam-build`
picks the keyword build for you.

## cargo-binstall

```sh
cargo binstall yidam
```

Use this option if you already have cargo-binstall. It downloads the default build.

**On Linux, binstall needs glibc 2.39.** It names the asset by target alone, so it fetches the
default build. On glibc 2.35 to 2.38, use [the install script](#the-install-script) instead.

## Claude Desktop, as a bundle

Download the `.mcpb` for your machine from the [CLI releases](https://github.com/rigpai/yidam/releases).
Drag it onto the Extensions pane in Claude Desktop.
On Windows, choose `x86_64-pc-windows-msvc-keyword`. On a Mac, you can also run the matching command below.

```sh
open yidam-0.39.0-aarch64-apple-darwin.mcpb    # Apple silicon
open yidam-0.39.0-x86_64-apple-darwin.mcpb     # Intel
```

Select the repository to serve when the installer asks.
The bundle runs the MCP server inside Claude Desktop on macOS or Windows.
For commands in a terminal, install the CLI separately. On [Windows](#windows), use the ZIP.

[Configure Claude Desktop](mcp-server.md#claude-desktop-as-a-bundle).

## Windows

From `cli/v0.36.0`, each release carries a Windows build for x86-64. It comes in two files:

- An `.mcpb`, the [Claude Desktop bundle](#claude-desktop-as-a-bundle).
- A `.zip` that holds `yidam.exe`. Unpack it and put its directory on your `PATH`.

Both names end in `x86_64-pc-windows-msvc-keyword`. Both are on the [releases page](https://github.com/rigpai/yidam/releases), each with a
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
cargo install --git https://github.com/rigpai/yidam --tag cli/v0.39.0 --locked yidam
```

Use `--locked` to build with the dependency versions recorded in the release.
You can also install from [crates.io](https://crates.io/crates/yidam) with `cargo install yidam`.
That command resolves dependencies again.

On Linux with glibc below 2.39, [build without `vector-read`](#build-from-source-without-vector-read).
On Intel Macs, [install ONNX Runtime](#check-which-build-you-have) for semantic search.

**MSRV is Rust 1.89**, the minimum Rust version for building this release.

## Verify the install

```console
$ yidam --version
yidam <version> (<commit>) [reports vector-read index export-graph calculators-gluon source-transforms tonpa serve-http vault-s3 s3-vectors catalog-fetch pdf-text github-app]
```

The first line shows the version, build commit and enabled features.
The example shows the default build. Look for `vector-read` to check whether your build supports semantic search.
The keyword build omits that feature.

In a derived repository, run [`yidam doctor`](troubleshooting.md).
Check the running binary, the order of directories on `PATH` and the age of the inherited files.

## Check which build you have

Compare the features in your version output with this table.
The keyword build for Linux and [Windows](#windows) omits `vector-read` and its alias `index`.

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
| `calculators-gluon` *(default)* | The typed calculator arm (RFC-0042) — a calculator whose entry point is typechecked `Corpus -> Computed`, so the executor can decline it before it runs. Declared as `run = { gluon = "…" }`; a build without it parses the declaration and declines the step by name | **+69 packages, +6.8 MB** on an Arm Mac, and up to +8.0 MB on Linux. [RFC-0048 §6](rfcs/0048-source-packs.md#6-pure-gluon-transforms) has the figure for each release target |
| `source-transforms` *(default)* | A source pack's `describe` and `extract` transforms (RFC-0048), run in the calculator arm's closed prelude over a JSON, XML or CSV response the host parses. Implies `calculators-gluon`. A build without it checks the rest of a pack, drafts an entry from the pack's templates and names the fields it could not fill | **+1 package** (`quick-xml`) over `calculators-gluon` |
| `symbol-pins` | Symbol-grained staleness of a pinned read (RFC-0051 §4.1): a catalog pin naming a `symbol` in a Rust, Python or TypeScript file comes due when that item changes, not when anything in its file does. A build without it reads every pin at file grain and says so on the clock line, which can only report more reads due | **+6 packages, +4.6 MB**, all MIT. tree-sitter and three grammars, each compiled from C at build time; the grammar tables are most of the size |
| `full` | All of the above | |

The default build includes `clone`, `overlay` and both server transports.
The `vector-read` feature lets you build and read a vector index.

**Intel macOS** requires ONNX Runtime 1.24 or newer for commands that use an embedding model.
Run `brew install onnxruntime` or set `ORT_DYLIB_PATH` to an existing `libonnxruntime.dylib`.

**Linux** requires glibc 2.39 or newer for the default release build.
For glibc 2.35–2.38, use the install script. It selects `yidam-<version>-<target>-keyword.tar.gz`.
The keyword build changes three things.

- `index build` and `index push` are not in it.
- `retrieve` over MCP is keyword-only, from a local index or a vector bucket alike, and says so.
- A query's vector anchor falls back to keyword matching in the same way.

Homebrew, the mise `github:` backend and cargo-binstall always fetch the default Linux build.
In a derived repository, run `mise run yidam-build` to select a compatible build.
For glibc 2.35–2.38, this task puts the keyword build in `.yidam/bin`.
Keep that directory ahead of mise’s shims on `PATH`.

On older Linux systems, check `[build] features` before compiling.
Explicit requests for `vector-read`, `index` or `full` can cause linking to fail.

### Build from source without `vector-read`

Use this command for keyword search on Linux with glibc below 2.35.

```sh
# The default set less the embedding model: no ONNX Runtime, keyword retrieval only.
cargo install --git https://github.com/rigpai/yidam --tag cli/v0.39.0 --locked \
  --no-default-features \
  --features reports,tonpa,vault-s3,s3-vectors,export-graph,serve-http,catalog-fetch,pdf-text,github-app,calculators-gluon,source-transforms \
  yidam
```

### Build with all features

```sh
# Everything, including the SQLite export and symbol pins.
cargo install --git https://github.com/rigpai/yidam --tag cli/v0.39.0 --locked \
  --features full yidam
```

`--features full` requires a C toolchain on the build machine. That is the
maintainer's build — see [Contributing](contributing.md), where `mise install` provisions all
of it.

## Upgrade

Use the same method you used to install yidam.

- For Homebrew, run `brew upgrade yidam`.
- For cargo-binstall, run `cargo binstall yidam`.
- For the [install script](#the-install-script) or [mise](#mise), repeat the installation command.
- For [Windows](#windows), replace the executable with the new version from the ZIP.

A derived repository records its template commit and associated CLI release in [`.yidam.toml`](configuration.md#yidamtoml).
Upgrading your installed CLI leaves the inherited template unchanged.
Use `mise run yidam-vendor-update` to [update the inherited files](versioning.md).

## Uninstall

```sh
rm ~/.local/bin/yidam             # script (or "$YIDAM_BIN_DIR/yidam")
brew uninstall yidam              # tap
cargo uninstall yidam             # cargo install / binstall
```

Nothing is installed outside that binary. A derived repository's `.yidam/` is its own content
and is unaffected.
