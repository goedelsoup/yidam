### `samudaya-audit` exits 1 when a seed has a problem

**`yidam samudaya-audit` now fails on what it finds (#2727).** It printed each problem and exited 0,
though `yidam --help` lists it with the gates. It exits 1 on any of these:

- a header that does not parse
- a missing `kind:`, or one that is not a seed kind
- a seed with no `# ` title
- an augmentation with no `constitutional:` flag

**Two lines are now notes.** A constitutional augmentation with no `.rego` rule beside it is printed as
`note:`, not `[warn]`. So is a rule with no `_test.rego`. Neither counts as an issue, and neither fails
the audit.

**Seeds are read in a repository under a directory named `examples`.** The audit skipped them all there
and exited 0. It skips only `samudaya/examples/`.

**What to do.** Nothing, if no script runs this command. No workflow or task that yidam scaffolds runs
it. A script that runs it under `set -e`, or before `&&`, now stops at a bad seed. Fix the seed it names.
