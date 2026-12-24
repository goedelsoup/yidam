### `vault push` and the release gate refuse for a private role, index or embedding set

**A push or a release that worked may now refuse (#2666).** A bundle packs `.yidam/roles` and
`.yidam/index`. `yidam vault push --bundle` and the release gate did not check either one. With a
role declared private, the push sent its text and exited 0. Both now refuse and name the path.

**An index or embedding set declared private is no longer pushed.** `vault push --index` checked the
corpus and the catalog, and not `.yidam/index`. `vault push --embeddings` did not check
`.yidam/embeddings`. Declaring only that directory now refuses the push. `yidam index push`
refuses for it too.

**A refused `--index`, `--embeddings` or `--bundle` push now exits 1.** It exited 0 before, so a
script or a job could go on as if the artifact were stored. `--dry-run` exits 1 too. Another artifact
named in the same command is still sent and recorded first. A catalog artifact skipped for its licence
or a private path still leaves the exit at 0.

The inherited index workflow now fails at its push if `.yidam/index` is declared private. A corpus
that declares nothing private sees no change.

**A line nobody can apply now refuses too.** Before, `../x`, `/x`, `x/*` and `x # why` matched
nothing, so the push went ahead. So did a line in Windows spelling, such as `x\y` or `C:/x`, on every
system (#1673). A leading `./` was also missed, and now names its path. These read
`.yidam/private-paths` strictly now, and quote the line:

- `yidam vault push`, for catalog artifacts, `--index`, `--embeddings` and `--bundle`
- `yidam policy gate`, which the CI privacy job, the release gate and the index workflow run
- `yidam native-skills`, which leaves private skills out of its list

**What to do.** Write one path per line, relative to the repository root, with `/`. Put a comment on a line of
its own. For a private role, keep two repositories. See
[Two audiences are two repositories](sharing-derivations.md#two-audiences-are-two-repositories).

A bundle, index or embedding set you pushed earlier stays in the vault. If the corpus declared one of
the paths above private, the store may hold that text. The same is true if a line was written in a
form above.
