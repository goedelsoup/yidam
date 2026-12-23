### A server other machines reach can take proposals

**`yidam serve --mcp --http --drafts` offers `propose` off loopback (#429).** The server holds no git key.
It leaves each proposal in your vault as a draft. A scheduled sweep lands it on `propose/<head>`, or
refuses it and records why.

**Nothing changes until you pass `--drafts`.** Without it `[serve] act` is still refused off loopback.
The flag needs `--oauth`, `--vault-url` and a caller mapped in `[serve.oauth.authors]`.
Each draft commits as that person. `doubt` stays on local servers.

- **To land drafts**, run `yidam cluster land --drafts`, or schedule it with
  `yidam cluster workflow --sweep "*/5 * * * *"`. On S3 the sweep needs to list the bucket under `drafts/`.
- **To see what became of one**, call `propose` with `draft` set to the id it answered with.
- **If you call `cluster land` with neither flag**, it now refuses. It takes `--step-output` or `--drafts`.

[Cluster runs](cluster-runs.md#land-what-a-server-drafted) has the permissions and an example overlay.

**The MCP contract is 0.63.0.** Two more things in it affect a client you already run:

- **`propose` takes `draft`.** On a server that drafts, its answer carries a `draft` field, and `written` is null.
  A client must not read `branch` there as a branch that exists.
- **`query`, `pack` and `estimate` take a filter on a hop**, as `yidam query` does.
  They refused one with the code `parse` before.

### `serve --bundle` takes the bundle a landing names

The cluster guide said to serve a landing's `next.bundle`. That bundle is a git bundle, and the
server could read only a `.yiz`. It failed with "invalid gzip header". It now reads both.

A git bundle brings the corpus's own config. The server applies `[serve] tools` and the rest of it, and
withholds `act` unless you pass `--drafts`.
