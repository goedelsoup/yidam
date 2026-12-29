### `yidam clone` and `yidam overlay` copy the newest release

**Nothing to do for an existing repository (#1323).** Both commands copied the commit the template
checkout was on. That was usually unreleased `main`, which has no binary, so the new repository
compiled `yidam`. What changes:

- They copy the newest `cli/v*` release the checkout holds, and say which one.
- `--ref` names another tag, branch or commit. Use `--ref HEAD` for the old choice.
- A checkout with no release tag still gives the commit it is on.
- Uncommitted changes in the checkout are no longer copied. The pin never named them.
- Seed files under `samudaya/` still come from the checkout. Commit or stage them first.

A template cloned from a directory now pins the address that directory came from. `yidam-build` reads
a local origin the same way, so an existing pin downloads its release after the next re-vendor.
