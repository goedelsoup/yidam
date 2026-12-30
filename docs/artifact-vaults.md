# Artifact vaults

A **vault** stores [artifacts](vocabulary.md#storage-and-distribution) such as papers and search indexes.
Git stores a pointer that identifies the bytes by their digest and names the permitted vault.
Use the digest to check that a retrieved file matches the committed record.

**Back up files you cannot replace.** If you lose the vault, git preserves the pointer.
You can rebuild a derived index or fetch a paper again if the source remains available.
A pointer alone cannot restore the file.

## The default: no vault configured

Until you configure a store, yidam keeps artifacts in a machine-wide cache.
You can run `yidam vault put`, `path` and `verify` outside a repository.

```sh
yidam vault put ~/Downloads/pearl-2009.pdf   # prints the content address
yidam vault verify                           # re-hashes everything cached
```

The shared cache stores one copy of a paper even if two repositories cite it.
Find it at `$XDG_CACHE_HOME/yidam/vault` or under `YIDAM_CACHE_DIR`.
On Windows the default is `%LOCALAPPDATA%\yidam\vault`. Check redistribution rights separately.

## Declare a store

```toml
[vault.default]
url      = "file:///mnt/archive/yidam"
audience = "Who can read this store, and why that is acceptable."
```

Set `audience` to describe who should have access. This field is required.
Configure access controls on the store itself. The CLI cannot verify who has access.

A store can live inside the repository. `url = "file:vault"` names `vault/` beside `.yidam/`.
It is the same store in every copy of the repository, wherever the copy is.
The path is relative to the repository root, not the working directory, and may not use `..`.
A cluster run refuses this spelling, because a pod mounts its vault at an absolute path.

`s3://bucket/prefix` works too, with `region`, `endpoint` and `path_style` for anything
S3-compatible. **Credentials come from the environment only** — `.yidam/config.toml` is
committed and must never carry one. See [CLI reference](cli-reference.md#s3-compatible-stores)
for the variables.

## Use two stores for two audiences

A repository's own index and a licensed PDF it obtained have different readerships, and one
store cannot express both. Each vault declares what it `holds`:

```toml
[vault.default]
url      = "s3://corpus-artifacts/yidam"
audience = "Anyone who can read this corpus. Derived output only."
holds    = ["index", "embeddings", "bundle"]

[vault.sources]
url      = "s3://licensed-sources/yidam"
audience = "The sangha. Documents obtained under a licence to read, not to host."
holds    = ["catalog"]
```

With more than one vault, **every** vault declares `holds`. A vault claiming nothing would have
to be the catch-all for whatever the others did not take. Routing by default is how a licensed
document ends up in the store meant for public output.

A record's own `vault:` overrides the route its kind would take. `vault: none` is a route — the
local cache and nowhere else — spelled rather than omitted. That keeps *nobody has decided* and
*decided to keep it here* as different states.

## What `vault push` refuses to send

Check redistribution rights and private paths before you push.

**Fetched artifacts.** By default, `vault push` skips catalog artifacts.
Set `redistributable: true` on the record only if you have permission to share the file.

**Derived artifacts.** An index contains the text of each node.
Before uploading it, `push --index` checks which paths contributed to it.
The same check covers embeddings and bundles.

| Artifact | Derived from |
|---|---|
| `index` | `.yidam/corpus`, `.yidam/catalog`, and `.yidam/index` itself |
| `embeddings` | `.yidam/corpus`, `.yidam/catalog`, and `.yidam/embeddings` itself |
| `bundle` | `.yidam/corpus`, `.yidam/catalog`, `.yidam/skills`, `.yidam/decisions`, `.yidam/roles`, `.yidam/index`, and `.yidam/bundle.yiz` itself |

If `.yidam/private-paths` covers any of these paths, the command refuses the push and names the conflict.
[Other publishing commands](sharing-derivations.md#two-audiences-are-two-repositories) apply the same rule.
Declaring `.yidam/bundle.yiz` refuses the bundle whether or not one is built yet.
The push then exits 1. A refused catalog artifact is skipped instead, and the push exits 0.

**A bundle built over uncommitted edits is refused too.** Its manifest says `uncommitted: true`, so
the commit it names does not hold its contents. Commit the edits and build it again. Or pass
`--allow-uncommitted` to send it as it is. See [What a bundle
is](sharing-derivations.md#what-a-bundle-is).

**A text reading goes where its PDF goes.** `catalog extract` records a reading under the PDF's
record. The reading takes the PDF's `vault` and `redistributable`. The text of a document has the
licence of the document.

**`.yidam/private-paths` applies over the top of both**, and is checked first. It is a
statement about this repository that the person running the command can act on. A licence is a
fact about a third party they may not be able to change at all.

## Share the vector index through a vault

`.yidam/index/` is built by `yidam index build`, which every released binary carries, and
nothing keeps the index in git. Building one is minutes of embedding. Without a channel it is
rebuilt on every clone, or exists only where someone ran it. The vault is the channel
between them:

```sh
yidam vault push --index                     # where one was built
git add .yidam/index.lock && git commit       # the only part that travels through git
yidam vault pull --index                     # anywhere else
```

`.yidam/index.lock` records the store and the hash.
A pull uses the recorded store even if you change the routing rules in `holds`.

The CLI packs the index directory into one deterministic archive and hashes it as a whole.
This keeps `corpus.arrow` and `meta.json` from different builds apart.

> **Check your build before pulling an index.** Reading the index requires `arrow-ipc`.
> Embedding the query requires the ONNX model.
> A binary built without `vector-read` can download an index and still report degraded retrieval.
> [Check which build you have](installation.md#check-which-build-you-have).

## The drafts area

A vault holds one thing no committed record names: `drafts/`, beside the artifacts. A server that
may not push leaves a proposal there, and a cluster's sweep lands it. It is the one part of a
vault that yidam lists. No `vault` command reads or writes it. See
[Land what a server drafted](cluster-runs.md#land-what-a-server-drafted).

## Finish a push that stopped part-way

`vault push` HEADs each artifact before sending it, so a re-run skips what the store already
holds. Every run is therefore a resume.

The transport sends a request up to four times when a connection resets or the store is busy.
S3 resets long-lived connections routinely, and a first push is the one large enough to meet
one.

A request that still fails ends the run. The summary line prints anyway, so the count of what
was sent stays on the terminal. The error then says that re-running continues from there.

## Materialize a file, and reclaim the space

Add `.yidam/vault/` to your git ignore rules first.
This prevents `git add -A` from picking up licensed files.
`yidam vault materialize` requires that rule before it creates hard links at `.yidam/vault/<entry slug>/<slug>.<ext>`.
If a cached file fails the digest check, the command names the file and refuses to use it.
Run `yidam vault pull --verify` to fetch a fresh copy.

`yidam vault pull pearl-2009` fetches one entry, and `yidam vault materialize pearl-2009` opens it.
Every catalog form of `push`, `pull`, `status`, `materialize` and `verify` takes such a target.
[Selecting artifacts](cli-reference.md#selecting-artifacts) lists the forms and the filters.

Run `yidam vault gc` to list cached artifacts without a committed reference in this repository.
Check the list against other repositories that share this cache.
For an artifact marked `vault: none`, the cache may hold your only copy.
Add `--yes` only when you’re ready to delete the listed files.

Run `yidam vault gc --damaged` to check cached files against their digests.
Review the damaged copies before adding `--yes`.
If you have no other copy, preserve any data you might recover first.

It also sweeps the `.part` and `.packing` files an interrupted write left, under the same `--yes`.
A file whose process is still running is a write in progress, and is left alone.

A `file://` store can hold a `.part` file too, from a `vault push` that was cut off. Another machine
may share that directory, so a process id there proves nothing. `gc` decides by age instead.
A store temporary over 24 hours old is listed, and `--yes` removes it. A younger one is counted
and left. `gc` reads only stores that are directories; it opens no other kind.

## What to run when something looks wrong

| | |
|---|---|
| `yidam vault list` | what is declared, what each holds, whether each store opens |
| `yidam vault status` | where each artifact goes and where it is, grouped by store |
| `yidam vault status --remote` | the same, having asked each vault — one HEAD per record |
| `yidam vault verify` | re-hash the cache; exits nonzero on anything that is not what it claims |
| `yidam doctor` | offline: are the vaults coherent, are credentials present, is anything stranded |

`doctor` warns when two vaults use the same credentials. One account can own two buckets.
If you intended to isolate the vaults, check each store’s credentials.

The design and its rejected alternatives are in
[RFC-0023](rfcs/0023-remote-vaults.md).
