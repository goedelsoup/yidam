### The `--staged` gates refuse a corpus link that leads out of the commit

**Check this if a pre-commit hook of yours runs a gate with `--staged` (#2985).** `graph-check`, `lint` and
`regen --check` used to read files through such a link. The commit holds the link alone, so the gate
answered for files that are not in it. Each now exits 2, and names the link and where it leads. This lists the links
git tracks in your corpus:

```sh
git ls-files -s .yidam | grep ^120000
```

You have nothing to do if it prints none. A relative link to a path in the same repository still works.
For any other, the repair depends on where the link leads:

| The link leads to | Repair |
|---|---|
| This repository, by an absolute path | Write it as a relative link. The refusal prints the text |
| Anywhere else | Put a copy of the files in its place, or add them as a submodule |

Stage the change, then commit. To commit before you repair it, run the gates without `--staged`. They read
the working tree and follow the link.

**A link outside `.yidam/` that leads out is now left out of what a gate reads.** The gate prints a warning.
`lint` can report a citation of a file behind it, as it would in a fresh clone. `regen --check --staged` is refused where a block
reads what is behind it.

**A submodule that holds a part of the corpus can now stop a commit (#2974).** That was a warning. All three
gates refuse where a submodule under `.yidam/corpus` cannot be read at the commit in the index. `lint`
does so for `catalog`, `decisions`, `sangha` and `skills` too. Run `git submodule update --init` with the path that is
named.

**Other refusals now name a step that works (#2995).** One is for a corpus that git ignores, and one for a
corpus that the commit deletes. A third is for a `.yidam` link to files that are not staged. That passed where the link was `.yidam/corpus`.
