### `yidam migrate` follows every reference to a node it moves

`migrate class`, `migrate split` and `migrate merge` used to edit the `target:` links to a moved node and the
ids in `.yidam/bench/`. They now edit what `yidam rename` edits:

- **Markdown links**, in `.yidam/`, in `docs/`, and in every other Markdown file git tracks.
  Files under `[object] paths` are included.
- **`cites:` entries** that name a node of this corpus, and **`references:` entries**.
- **Links to the class file or its directory**, for `migrate class` only.

These commands can now change files outside `.yidam/`. Use the printed `stage:` line, which names them. The
migration record lists them too.

Preview the change, apply it, then check the corpus:

```sh
yidam migrate --dry-run class gage station
yidam migrate class gage station
yidam lint
```

**Read the lists at the end of the output.** They name each line that the command left:

- Words that name the old path and are not a link. The list now covers YAML files and `docs/`. It leaves out
  a file name alone, such as `canyon-outlet.yml`, because that name did not change.
- After a merge, each link to the class file or the directory that is gone. Decide what each one names now.
- Records that must stay as written, and files in a region that `.yidam/authorship.yml` declares.

A script that reads the edit count in the commit subject of `migrate class` can see a larger number.
