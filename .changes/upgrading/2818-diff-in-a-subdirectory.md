### `diff` names a node the same way wherever the corpus sits in its repository

**A path changes for a corpus below the top of its git repository (#2818).** Say the corpus is in
`sub/`. `yidam diff --root sub` printed a node as `sub/.yidam/corpus/concept/a.yml`. It now prints
`corpus/concept/a.yml`, as it does for a corpus at the top. `YIDAM_ROOT` behaves the same way. So
does `nodes[].node` under `--format json`.

A script that removed the longer prefix can stop. One may have opened that path from the top of the
repository. It should now put the report's `root` and `.yidam/` in front.

`claims_changed` can also rise for such a corpus. `diff` did not find its class files. It missed a
retag in a property declared `type: claim`, and now counts it.

A corpus at the top of its repository reads as before.
