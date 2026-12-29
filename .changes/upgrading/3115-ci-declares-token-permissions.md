### The scaffold's `ci.yml` declares a read-only token, and `doctor` names a workflow that declares none

**Add two lines to your `.github/workflows/ci.yml` by hand (#3115).** Put them above `jobs:`.

```yaml
permissions:
  contents: read
```

The scaffold's `ci.yml` declared no `permissions:`. Its jobs ran with the repository's default
token. Where that default is read and write, a pull request's code could push. Nothing in the
workflow writes.

**What a new repository gets.** A repository made by `yidam clone` or `yidam overlay` from this
release has the block at the top of `ci.yml`.

**What an existing repository gets, and when.** A re-vendor rewrites only the `YIDAM:CI` region
of `ci.yml`. The top of the file is yours, so the block does not arrive there on its own.

- After the next `mise run yidam-vendor-update`, the `privacy` and `corpus` jobs each carry
  `permissions: contents: read`.
- The jobs outside the region are unchanged: `detect`, `watch`, `crates`, `packages` and `web`.
  They keep the default token until you add the top-level block.

**What `yidam doctor` says.** The `workflows` row now warns on any file in `.github/workflows/`
with no `permissions:`. It names the file. A workflow passes with the block at the top or on
every job. So an existing repository sees a `warn` after the upgrade, until the two lines are in.
A warning fails only `yidam doctor --strict`. The row reads your own workflows too.

**If a job of yours needs to write.** Declaring one permission sets every other to none. Give
that job its own `permissions:` block. The scaffold's other three workflows already declare theirs.
