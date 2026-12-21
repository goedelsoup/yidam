### A `measures` script reads the parameters its norm holds

A role may declare `[norms.parameters.<name>]` with `type = "number"`.
A norm's property of that name is then passed to its `measures` script.
The script reads it on each selected node's signal row, beside `selected`.

`intersect run` and `intersect check` reports gain `parameters` on a norm's row.
A landed record carries the field with the row.

An older CLI refuses a role that declares parameters, because `role.toml` admits no unknown key.
A rule corpus that adds one asks its hosts to upgrade the CLI.
