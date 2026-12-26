### `diff` names a node the same way wherever the corpus sits in its repository

**A path changes for a corpus below the top of its git repository (#2818).** Say the corpus is in
`sub/`. `yidam diff --root sub` printed a node as `sub/.yidam/corpus/concept/a.yml`. It now prints
`corpus/concept/a.yml`, as it does for a corpus at the top. `YIDAM_ROOT` behaves the same way. So
does `nodes[].node` under `--format json`.

A script that removed the longer prefix can stop. One may have opened that path from the top of the
repository. It should now put the report's `root` and `.yidam/` in front.

`claims_changed` can also change for such a corpus, up or down. `diff` looked for its class files at
the top of the repository. With none there, it missed a retag in a property declared `type: claim`.
With another corpus there, it read that corpus's class of the same name.

With `diff.relative = true` in git's config, `diff` lost such a corpus's labels, edges and claim
counts. It now reports them.

A corpus at the top of its repository reads as before.
