### A REGEN block leaves out what git ignores

**This affects a repository with an ignored file that a block counted (#3232).** Such a file can be a
node, a catalog entry, a skill, a decision, an ask or a manifest. It can also be a settings file, such
as `.yidam/config.toml`. The block was right in your checkout and wrong in every clone. Blocks now leave
those files out. An untracked file that git does not ignore still counts.

Nothing else changed. `lint`, `graph-check`, queries and reports such as `yidam status` still read
every file on disk.

**What to do.** Look for a stale block, in the checkout that has the ignored files:

```sh
yidam regen --check
```

If it names one, refresh it. Until you do, that check fails in your checkout and in CI:

```sh
yidam regen --commit
```

To see which files are left out:

```sh
git ls-files --others --ignored --exclude-standard -- .yidam/corpus .yidam/catalog .yidam/skills .yidam/decisions .yidam/asks .yidam/computed .yidam/config.toml
```

To count one of them, put it in the commit with `git add --force <file>`.

**Does your CI write an ignored file before it runs the gate?** An example is a table in
`.yidam/computed/`. A `signal` block that quotes an ignored table is now refused, and the message names
the table. Commit the table, or take the block out.
