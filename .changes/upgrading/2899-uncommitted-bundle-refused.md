### A bundle built over uncommitted edits is not sent

**`yidam vault push --bundle` refuses a bundle that says `uncommitted: true` (#2899).** So does
`yidam policy gate disclose/derived --kind bundle`, where `.yidam/bundle.yiz` is there. Each exits 1
and names the flag that accepts it, `--allow-uncommitted`. A rule in `.yidam/policy/` does not accept
one. A bundle of a clean tree is sent as before, and so is one an older `yidam` built.

**What to do.** Commit the edits and run `yidam bundle` again. A scaffolded `release.yml` now asks the
gate after it builds the bundle. An existing repository keeps its own `release.yml`. To add the check
there, put this step between the build step and the publish step:

```yaml
- name: The bundle must hold what its commit holds
  run: yidam policy gate disclose/derived --kind bundle
```

**`tonpa.lock` records the mark (#2900).** An entry for such a bundle has `uncommitted = true` beside
its `commit`. A lock without the field still reads. `yidam tonpa install` and `yidam tonpa update` add
it from the bundle already installed. An older `yidam` reads a lock that has the field, and drops the
field when it writes the lock again.
