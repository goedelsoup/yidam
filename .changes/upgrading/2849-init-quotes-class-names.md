### `yidam init` quotes a class name that YAML would not read as text

`yidam init --class null` wrote a corpus that failed its own gate. So did `true`, `123` and `1e3`.
`init` now quotes such a name where it writes it. Ordinary names are written as before.

A corpus already written this way is not changed. Quote the name after each `class:`, `target:` and
`label:` key by hand, as in `class: "123"`.
