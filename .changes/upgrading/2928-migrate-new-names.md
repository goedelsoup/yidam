### `migrate` refuses a new name that a query cannot write

**`yidam migrate property` and `migrate retype` no longer leave a file that does not parse (#2928).**
Each wrote the new name as you typed it. A name such as `a: b` then broke the class file, and a
property's name broke every instance too. `migrate class` did the same to a class that nothing links to.

**Such a name is now refused, and nothing is written.** A new class, property or type name takes
letters, digits, `-` and `_`, and starts with a letter or `_`. That is what `yidam query` can name.
YAML readers differ on some words. So `true`, `null`, `yes`, `no`, `on`, `off`, `y` and `n` are
refused too.

**Some names that were taken before are refused now.** `a b` is one, and so are `9a` and `é`. A name
that your corpus already uses keeps working. You can still migrate from it.

**`migrate split` and `migrate promote` hold a new class to it too.** It must still be lowercase, with
single hyphens. `9a` was taken before, and is refused now.

**`migrate promote` holds `--map KEY=PROPERTY` to the same rule** where it drafts the class. It also
drafts a class that parses where the list's own name is quoted.
