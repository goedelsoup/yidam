### `migrate` refuses a new name that a query cannot write

**`yidam migrate property` and `migrate retype` no longer leave a file that does not parse (#2928).**
Each wrote the new name as you typed it. A name such as `a: b` then broke the class file, and a
property's name broke every instance too. `migrate class` did the same to a class that nothing links to.

**Such a name is now refused, and nothing is written.** A new class, property or type name takes
letters, digits, `-` and `_`, and starts with a letter or `_`. That is what `yidam query` can name.
`true` and `null` are refused too, because YAML does not read them as text.

**Some names that were taken before are refused now.** `a b` is one, and so are `9a` and `é`. A name
that your corpus already uses keeps working. You can still migrate from it.

**`migrate promote` holds `--map KEY=PROPERTY` to the same rule** where it drafts the class. It also
drafts a class that parses where the list's own name is quoted.
