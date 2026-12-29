### `yidam init` refuses where git ignores a file it would write

An exclude rule could cover some of what `init` writes, from `core.excludesFile` or a `.gitignore`.
`init` wrote the files, and the `git add -A && git commit` it printed left the covered ones out. The
gates still passed there, and a clone of the commit held no corpus.

It now refuses before writing anything, and names each ignored file and the rule. Take the rule out
or narrow it, and run the command again. Outside a git repository `init` refuses as it did before.
