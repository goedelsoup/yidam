### `yidam migrate split` and `promote` read `aliases:`

**Nothing to change (#3182).** It matters only if your classes declare `aliases:`.

`yidam migrate split reach canyon lower-canyon` used to copy the `aliases:` of `reach` to `canyon`. Each name
then belonged to two classes, and `alias-collides` failed in `yidam lint`.

- The old class now keeps its aliases. The new class is written without `aliases:`.
- Where the old class declares the new class's name as an alias, that alias is dropped. The migration record
  keeps it under `removed:`.
- Where a third class declares the new name as an alias, the split is refused.

`yidam migrate promote` is now refused where any class declares the name of the class it would create as an
alias. Promoting into a class that exists is unchanged.

Each refusal names the class and the alias. Remove the alias there first, or choose another name.

If an earlier split left one alias on two classes, remove it from one of them.
