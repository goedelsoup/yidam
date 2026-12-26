### `phase start` records the files its commit holds

**A phase record's digests are now those of the files at `input.commit` (#2851).** `yidam phase start`
used to read the manifest, the config and the kuten from the working tree. So an uncommitted edit was
recorded beside a commit that did not hold it.

| Uncommitted | Before | Now |
|---|---|---|
| An edit to `.yidam/capabilities.toml` or `.yidam/config.toml` | The digest of the edited file | The digest of the committed file |
| A new config file | The digest of that file | The digest of nothing, as for no config |
| An adopted or changed kuten | Its name and revision, and `--type` checked against its list | Those the commit holds |

When one of those files differs in the working tree, the command names it in one line on stderr. The
line starts `note:`. The exit code and the report's shape are unchanged.

**What to do.** Commit the manifest, the config and the kuten before you start a phase that should
record them. Records already written keep their digests.
