### `yidam rename` follows every reference

`yidam rename` used to edit the `target:` links to a node and the ids in `.yidam/bench/`.
It now edits these references too:

- **Markdown links**, in `.yidam/`, in `docs/`, and in every other Markdown file git tracks.
  Files under `[object] paths` are included.
- **`cites:` entries** that name a node of this corpus. An entry with a `package:` stays.
- **`references:` entries.** An entry with an `@` revision, or in another corpus, stays.
- **`class:` and the `instance-of` link**, when the node moves to another class.
- **A catalog entry's `name:`**, where it was the old file name. A title stays.

The edits are still not staged. Preview them, apply them, then check the corpus:

```sh
yidam rename concept/old concept/new --dry-run
yidam rename concept/old concept/new
yidam lint
```

**Read the lists at the end of the output.** They name each line that the command left:

- Words that name the node and are not a link, such as `old.yml:12`.
- Records that must stay as written: `.yidam/constitution/`, and the positions, resolutions and commitments in
  `.yidam/sangha/`. `yidam lint` still reports a link in one as `broken-prose-link`.
- Links in the records of past commands, such as `.yidam/migrations/`. `yidam lint` reports these too.
- Files in a region that `.yidam/authorship.yml` declares.
- Properties and links that the new class does not allow. Decide what each one becomes.

The list no longer holds lines about another file, such as `very-old.yml` for `old.yml`.
It also leaves out REGEN blocks, whose command writes them again. It now includes lines in YAML files.

The commit subject counts each kind of reference. A script that reads `(3 inbound link(s) rewritten)` may now
see `(3 inbound link(s) and 2 prose link(s) rewritten)`.
