### `vault push` and the release gate refuse for a private role, index or embedding set

**A push or a release that worked may now refuse (#2666).** A bundle packs `.yidam/roles` and
`.yidam/index`. `yidam vault push --bundle` and the release gate did not check either one. With a
role declared private, the push sent its text and exited 0. Both now refuse and name the path.

**An index or embedding set declared private is no longer pushed.** `vault push --index` checked the
corpus and the catalog, and not `.yidam/index`. `vault push --embeddings` did not check
`.yidam/embeddings`. Declaring only that directory now refuses the push. `yidam index push` already
refused.

The gate exits 1. The push sends nothing and prints `refused:`, but exits 0, as it does for any
refused artifact. A script that needs to know must read the output, or run the gate first.

**A line nobody can apply now refuses too.** Before, `../x`, `/x`, `x/*` and `x # why` matched
nothing, so the push went ahead. A leading `./` was also missed, and now names its path. These read
`.yidam/private-paths` strictly now, and quote the line:

- `yidam vault push`, for catalog artifacts, `--index`, `--embeddings` and `--bundle`
- `yidam policy gate`, which the CI privacy job, the release gate and the index workflow run
- `yidam native-skills`, which leaves private skills out of its list

**What to do.** Write one path per line, relative to the repository root. Put a comment on a line of
its own. For a private role, keep two repositories. See
[Two audiences are two repositories](sharing-derivations.md#two-audiences-are-two-repositories).

A bundle you pushed earlier stays in the vault. So does an index or an embedding set. If
the corpus declared one of those paths private, the store may hold that text. The same is true if a line was written in a form above.
