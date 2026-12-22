### `migrate` promotes a list to a class, and names a decision

**`yidam migrate promote` (#2133).** It turns each entry of a list property into a node. The
list then goes from every instance and from the class. Each new node links back to its owner.

```sh
yidam migrate --dry-run promote model parameters parameter --name-from symbol --cites source
```

An entry with nothing to be named by is refused, with its line.
[RFC-0093](rfcs/0093-a-restructuring-is-one-command.md) has the argument.

**Every class change now writes a decision record too.** This covers `class`, `property`,
`retype`, `value` and `edge` as well. Without `--decision`, a draft appears in
`.yidam/decisions/`. Its rationale is marked `[open]`, and it is yours to write.

- **If you have written the decision**, pass its id: `yidam migrate --decision <id> class …`.
- **If a script commits `.yidam/corpus/` and `.yidam/migrations/` by path**, add
  `.yidam/decisions/`.
