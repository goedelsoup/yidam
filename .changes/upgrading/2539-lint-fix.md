### `yidam lint --fix` makes the repairs that leave no choice

**`yidam lint --fix` edits files for six checks (#2539).** They are the three line-citation checks,
`property-type`, `broken-prose-link` and `catalog-pin-abbreviated`. Each repairs only a finding with
exactly one correct edit. Run `yidam lint --fix --dry-run` first to read the diff.
[The reference](cli-reference.md#checks-and-gates) says when each applies.

**It never writes `.yidam/lint-baseline.yml`.** If it repairs a finding your baseline lists, the gate
fails until you remove that entry. `--fix` names each one.

**A finding in `lint --format json` may now carry `fix`.** It is a new field, and `format_version` is
still `"1"`. Each edit says which file and range to replace, what is there now, and what to write.
Do nothing unless you want to read it.
