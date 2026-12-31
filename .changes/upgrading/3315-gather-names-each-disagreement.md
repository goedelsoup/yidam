### `gather` gives each disagreement a file of its own

`yidam gather` wrote each disagreement to a file named after its key. The keys `C`, `C++` and `C#` all
became `c`, so they shared one file. The last one replaced the others, and no message said so.

A name that loses part of its key now ends in a short hash of the key, as in
`gather-peaks-c-<hash>.yml`. Capitals, spaces, punctuation and letters such as `ü` or `日` do not fit in
a name. Nor does the end of a very long key. A key of lowercase letters, digits and single hyphens keeps
its file name, unless it is very long.

**To get back what was lost**, run each gather again, and merge what it proposes. That gives every
disagreement between the peers you have installed now. An older one is still whole in its own commit.
This lists them, with the key at the end of each line:

```sh
git log --all --grep='^Gathered by .yidam gather' --format='%h %s'
```

Give `git show` the hash of the one you want. A squash merge drops these commits, unless you kept the
`propose/gather/*` branch.

**To remove the old files**, merge the new proposal first. `gather` does not touch a file under its
old name, because you may have answered it or linked to it. So the same question is then in two files.
This puts the two next to each other:

```sh
git grep '^label:.*disagree on' -- '.yidam/corpus/*/gather-*.yml' | sort -t: -k3
```

Where two lines have the same label, the file with no hash is the old one. If you changed it, move your
changes to the new file. Then look for links to it, correct them, and remove it. For the old file
`question/gather-peaks-c.yml`:

```sh
git grep -n 'gather-peaks-c\.yml' -- .yidam ':!.yidam/runs'
git rm .yidam/corpus/question/gather-peaks-c.yml
```

**A gather now stops** where it would replace a file that another gather wrote. The gather `peaks` with
a key `c`, and a gather called `peaks-c`, both write `gather-peaks-c.yml`. The message names both gathers
and the file, and says what to rename.
