### `yidam init --example` refuses where git ignores one of its files

An exclude rule could cover a file of the example, from `core.excludesFile` or a `.gitignore`.
`init --example` then wrote every file and failed at `git add`. A second run was refused.

It now refuses before writing anything, and names each ignored file and the rule. Take the rule out
or narrow it, and run the command again.
