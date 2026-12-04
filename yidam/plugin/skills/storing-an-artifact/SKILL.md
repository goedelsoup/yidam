---
name: storing-an-artifact
description: Use in a repository with a .yidam/ directory when bytes are too large, too derived or too licensed for git, such as a fetched paper or PDF, a built vector index, an embeddings set or a bundle that a second machine needs. Covers putting, pushing, pulling and checking artifacts in a vault, and what a push refuses to send. Runs the CLI, since no tool of the server writes to a store. Triggers on "vault", "store this PDF", "share the index", "push the index", "yidam vault", "content address", "redistributable", "private-paths", "index.lock", "where do the bytes live".
---

# Storing an artifact

A vault stores bytes. Git stores the record of them: which bytes, by content address, and which
vault they are allowed in. Every pointer into a vault is a committed file, so a stale vault cannot
lie, and losing one costs the time to re-fetch and no claim.

A corpus with no vault configured is not degraded. Artifacts sit in a machine-wide cache, and
`yidam vault put`, `yidam vault path` and `yidam vault verify` work against it with no
configuration at all.

Nothing here is a tool call. The server reads the corpus; the writes below are CLI.

## Orient before sending anything

```
yidam vault list
yidam vault status
```

`yidam vault list` shows the stores declared, what each holds, and whether each opens. `yidam
vault status` shows what the corpus names, where each artifact is routed, and where it is on this
machine. Both are read-only and offline; add `--remote` to ask each store, one HEAD per record.
The hyphenated `yidam vault-status` is a different command: it writes the README block.

## Which job you are doing

- **Keep a file you fetched.** `yidam vault put <path>` hashes it into the cache and prints the
  address. The bytes stay out of git; the catalog's record of them is what a later push reads.
- **Get bytes back.** `yidam vault get <sha256>` reads the cache, else the store. `yidam vault
  path <sha256>` only says where, and exits nonzero if it is absent. `yidam vault materialize`
  hardlinks cached artifacts into `.yidam/vault/` under names a person can open.
- **Share the vector index with another machine.** On the one that built it, `yidam vault push
  --index`, then commit `.yidam/index.lock`, the only part that travels through git. Anywhere
  else, `yidam vault pull --index`. `--embeddings` and `--bundle` work the same way.
- **Send a fetched source to a shared store.** `yidam vault push`, after the checks below.

Run `yidam vault push --dry-run` first. It prints what would be sent, including the exact string
that would be signed, and sends nothing.

## The traps

- **A fetched file is not pushed unless its record says `redistributable: true`.** The default is
  refusal, because a first push would otherwise be a redistribution nobody chose. Do not set the
  flag to get a push through; whether a paper may be hosted is the person's call, not a state of
  the tool.
- **`.yidam/private-paths` is checked first, over both rules.** A path it names that the index or
  bundle was derived from refuses the push and names it. An index re-encodes node text verbatim,
  so a private source leaves with it. Say what was refused; do not edit the file to clear it.
- **With more than one vault, every vault declares what it holds.** Routing by default is how a
  licensed document reaches the store meant for public output. A record's own `vault:` overrides
  its kind's route, and `vault: none` is a route: the local cache and nowhere else.
- **A store's audience statement is required and nothing checks it.** Write who can read the store and why that is
  acceptable. Credentials for S3-compatible stores come from the environment only, never from the
  committed `.yidam/config.toml`.
- **`yidam vault gc` deletes nothing without `--yes`, and the cache is shared.** An artifact
  another repository on this machine names looks like an orphan from here, and one recorded
  `vault: none` is held nowhere else. Read the list, and show it, before `--yes`.
- **A pulled index is not a working one in a light build.** Reading it needs the vector-read
  feature and the embedding model; `yidam doctor` says whether this binary has them.
- **A push that stopped is resumed by running it again.** Each artifact is checked before it is
  sent, so a re-run skips what the store holds.

## When something looks wrong

`yidam vault verify` re-hashes the cache and exits nonzero on anything that is not what it claims.
`yidam doctor` checks, offline, that the vaults are coherent, credentials are present, and nothing
is stranded.

## Where the reasoning is

[Artifact vaults](https://goedelsoup.github.io/yidam/artifact-vaults/) for the design, the
two-store setup and the refusal rules, and
[the CLI reference](https://goedelsoup.github.io/yidam/cli-reference/) for each subcommand.
