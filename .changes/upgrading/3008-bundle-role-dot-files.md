### A bundle leaves out dot-named files in a role

**`yidam bundle` packs a role without its dot-named files and directories.** So do `export --format
bundle` and `export --format web`. Before, every file under `.yidam/roles/<role>/` was packed. A
`.DS_Store` or an editor's swap file was one of them. A file below a dot-named directory is left out
too. So is a role whose own name starts with a dot.

The warning about uncommitted edits no longer names these files. A bundle that differs from its
commit only by them does not say `uncommitted: true`. There is one exception: a role inside a
submodule or another nested repository. Git reports that repository as one path, so any change in it
still sets the field.

A dependency pinned to a commit is unchanged. It carries each role as that commit holds it.

**What to do.** Rebuild a bundle to drop these files. One that is already built still holds them, and
still installs and verifies. Rename a fixture, judge, measure or role whose name starts with a dot.
