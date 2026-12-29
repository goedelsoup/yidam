### A pinned path dependency is installed in CI from a remote

A dependency's copy under `.yidam/tonpa/` is ignored by git. A CI runner therefore had the lock
and no corpus to read. Every `cites:` into a dependency failed `lint` there, and passed locally.

The scaffolded `ci.yml` now runs `yidam tonpa install` before its gates. Take the new workflow
with `mise run yidam-vendor-update`. A fetched bundle needs nothing more.

A pinned path has no sibling on a runner. Name a git remote that holds the pinned commit:

```toml
[dependencies.sibling]
path = "../sibling"
rev = "<full sha>"
remote = "https://github.com/someone/sibling"
```

`yidam tonpa add <path>@<rev> --remote <git url>` writes the same. `install` reads the sibling
when it is there. Otherwise it fetches the commit from the remote and checks it against the lock.

A pinned path with no `remote` fails the new step on a runner, and the message names the key.
A CLI before this release refuses a `tonpa.toml` that holds `remote`, as it does any unknown key.
