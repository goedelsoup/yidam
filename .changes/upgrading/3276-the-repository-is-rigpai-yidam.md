### The repository is `rigpai/yidam`

**This affects anyone who installs or cites yidam by its old address (#3276).** The repository moved
from `goedelsoup/yidam` to `rigpai/yidam`. GitHub redirects the old address, so nothing stops working.

- **New corpora use the new address.** It is in `.yidam.toml`, in the `[tools]` entry of `mise.toml`,
  and in the default of `index.yml`. An existing corpus takes it on its second re-vendor.
- **`install.sh` downloads from the new address.** `YIDAM_REPO` still overrides it.
- **The MCP Registry name is `io.github.rigpai/yidam`.** The registry ties a name to the repository's
  owner. The entry under `io.github.goedelsoup/yidam` gets no more versions.
- **The Homebrew tap, the npm package, the editor extension and the crates keep their names.**

**What to do.** Nothing, unless a script calls `gh attestation verify --repo`. It needs the new name for a
release made after the move. For an older release, use `--owner goedelsoup` instead of `--repo`.
