### `yidam-vendor-update` stops where it cannot read a list of domains or packs

**Check this before you upgrade (#3317).** `mise run yidam-vendor-update` reads `prelude_domains` and
`prelude_sources` from `.yidam/decisions/proposals.yml`. It read only some YAML spellings. It took any
other for an empty list, deleted what was vendored, and exited 0.

The upgrade **to** this release still runs the old task, from your own `mise.yidam.toml`. So first write
both lists in a form the old task reads. Give each one line, with no quotes:

```yaml
prelude_domains: [hydrology, statistics]
prelude_sources: [courts@^0.1]
```

The file also needs LF line endings. This counts its carriage returns, and must print 0:

```sh
tr -cd '\r' < .yidam/decisions/proposals.yml | wc -c
```

If it does not, remove them:

```sh
tr -d '\r' < .yidam/decisions/proposals.yml > proposals.tmp && mv proposals.tmp .yidam/decisions/proposals.yml
```

Then upgrade, and look at what changed:

```sh
mise run yidam-vendor-update
git status --short .yidam/.vendor/domains .yidam/.vendor/sources
```

A line that starts with ` D` is a file the update removed. If a whole domain or pack went and you still
want it, run `mise run yidam-vendor-update` again. The second run is the new task. It brings the files
back, or it stops and says what to correct in the list.

**From this release on**, the task reads either list in every usual spelling. That includes quotes, comments,
CRLF, and a list over several lines. It stops before it changes anything in these cases:

- It cannot read a list. A bare name is not a list: write `[hydrology]`, not `hydrology`.
- `prelude_domains` names a domain that the template does not have. That was a warning before.
