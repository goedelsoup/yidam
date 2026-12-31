# Working on the CLI

The rules for `yidam/cli/`. The [root AGENTS.md](../../AGENTS.md) has the ones for the whole
repository, and [Contributing](../../docs/contributing.md) has the full guide.

## Running the tests

`mise run test-cli <filter>` runs the suite, or the tests whose name contains the filter. With
bare `cargo test`, the target decides what a filter can find:

| Target | What it holds |
|---|---|
| `--lib` | Unit tests under `src/` |
| `--bin yidam` | Modules declared in `src/main.rs`, `surface_roster` among them |
| `--test gates` | Tests that only read this repository, in `tests/gates/` |
| `--test suite` | Tests that run the binary, in `tests/suite/` |

- **Read the passed count.** A filter that matches nothing prints `ok. 0 passed` and exits 0.
- **Pass `--no-fail-fast`.** Without it, cargo stops at the first target that fails.
- **Do not commit or switch branches while the suite runs.** The binary carries the commit's hash,
  so the next build changes it under the tests still running.
- **Rebuild when you change `--features`.** `cargo build --features <set>` first, or the suite can
  run the binary from the last set.
- **A new test file is a `mod`** in `tests/gates/main.rs` or `tests/suite/main.rs`, not a new target.
- **Compare a golden's diff with what you meant to change.** `UPDATE_GOLDENS=1` writes whatever the
  binary says, a defect included.

## Writing the code

- **No `unwrap` or `expect` in production code.** Clippy refuses it, and `cargo test` does not. One
  that has to stay carries `#[expect(clippy::unwrap_used, reason = "…")]`. Moving the code away
  from that attribute is an error too.
- **Spawn git only through `yidam::git::run`.** `.paths` is for real files and `.patterns` for a glob
  this crate wrote. `.names` is for `hash-object` and `check-ignore`, which take no pathspec.
- **A corpus can sit below the top of its repository.** A reader of git history needs `--relative`,
  or `git::prefix` in front of the path in `<rev>:<path>`. Nothing fails without it, so test both
  layouts.
- **`Frontmatter` is shared by skills, agents and catalog entries.** Type a new key as a YAML `Value`
  and interpret it where it is read. A stricter type can fail another kind's whole header.
- **A new catalog location kind needs an arm in `resolve`**, in `src/cmd/catalog/location.rs`. No gate
  asks for it.
- **Every scaffolded corpus has `act = "when-identity"`.** A serve mode that cannot write withholds
  the act tools for that value. It refuses only `act = true`.
- **Read the diff of `src/cmd/mod.rs` after adding a module.** A line inserted above a gated module
  takes its `#[cfg]`.
- **Lint feature-gated code with the feature on and off.** `mise run check-features` does both.
- **A suite file that uses `std::os::unix` needs `#[cfg(unix)]`**, or the Windows job does not compile.

## Adding to a surface

Each of these is held in more than one place. Do them together, before the first full run.

| You add | Also change |
|---|---|
| A command | What `command_roster::` in the suite asks for, then the goldens |
| A flag, an environment variable or a file key | `surface/roster.json`. For a flag, its usage block in `docs/cli-reference.md`, and by hand any `mise.yidam.toml` description that names it |
| A `doctor` check | `want` in `tests/suite/doctor.rs`, the table in `docs/troubleshooting.md`, `surface/roster.json` |
| A lint check, or a new `rationale` | `checks.json` in the reports fixtures, a finding or a reason in `tests/suite/findings_corpus.rs`, `surface/roster.json` |
| A report field | `report.schema.json`, the report goldens, `surface/roster.json`, and `npm run gen:reports` in **both** `yidam/editors/vscode` and `yidam/editors/web` |
| An MCP tool or argument | `tools.json` first, since a call is checked against it. Then its `contract`, `VERSION`, the example in `README.md`, and a line in `CONTRACT_SHA`, all in `yidam/sdks/parity/mcp/` |
| A public item in `yidam-core` | Its version: the crate, the requirement in `Cargo.toml` here, and four lockfiles (`cli`, `cli/fuzz`, `sdks/rust`, `tests/harness`). A new public field on a struct is a breaking change |
| A `migrate` operation | [The table in Contributing](../../docs/contributing.md#adding-a-migrate-operation) |

These write the generated files:

```sh
UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --bin yidam surface_roster
UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --lib every_rationale
UPDATE_GOLDENS=1 cargo test --manifest-path yidam/cli/Cargo.toml --test suite -- report_goldens:: cli_reference:: coverage_matrix::
```

For the contract's ledger, copy the digest that `--test gates mcp_contract_digest::` prints. It is
over the parsed document and not the file's bytes.
