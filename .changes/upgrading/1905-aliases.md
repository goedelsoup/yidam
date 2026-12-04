### A node or a class can declare the other names it goes by

**`aliases:` is read on nodes and classes, and `alias-declaration-invalid` checks it (#1905).**

Each entry is a string, or a `name` with a `kind` of `former` or `abbreviation`.
A class may also name `alias_properties:`, properties whose values are further names.
Names are compared as labels are, with case and prose punctuation folded.
A full stop or apostrophe joins, so `U.A.W.` is `UAW`.
Signs, digits and symbols are kept, so `AT&T` is not `ATT`.

**What changes for you: a wrong alias is reported, and on a class it gates.**
An unreadable entry, an empty name, punctuation alone, or one equal to the label or another alias is a finding.
An `alias_properties:` entry must name a declared `string` or list-of-`string` property.
It must not name a `retrievable:` one.
An instance's finding is a warning, and a class's finding is an error.

**`alias-collides` reports an alias that is already another name (#1905).**
An instance alias equal to another same-class node's label, alias or slug is a warning.
A class alias equal to another class's name, label or alias is an error.
The two scopes never cross, and an entry already reported as invalid is not compared.

A corpus that writes no `aliases:` and no `alias_properties:` sees no change.
`yidam-core` 0.18, the Python and TypeScript SDKs 0.15 and parity 0.28 read the new field.

**A `class` argument may name a class by one of its aliases (#1905).**
`retrieve`, `list_nodes`, `claims` and `licensed_edges` try the class name first, then each kept alias.
An answer that went through an alias carries `class_resolved_from`, the argument as written.
An alias two classes share is rejected as `unknown-class`, naming both classes.
`yidam retrieve --class` resolves the same way.

**Reads carry the other names (#1905).**
`get_node` serves `aliases`, the node's own entries and its class's `alias_properties:` values.
Each entry is `{name}`, with `kind` when it declares one.
`licensed_edges` lists the class's own `aliases`.
A `retrieve` result carries `matched_alias` when one of its aliases is the whole query.
It is null otherwise, and it never changes the rank.
`yidam graph --format json` gives `nodes[].aliases` and `classes[].aliases` when they are not empty.
The MCP contract moves from 0.43.0 to 0.44.0.

**`export-rdf` writes aliases as SKOS labels (#1905).**
A node or class alias is a `skos:altLabel` in both Turtle and JSON-LD.
A `former` alias is a `skos:hiddenLabel` instead.
A node's labels include its class's `alias_properties:` values; a class's own are not inherited.
A corpus with no aliases exports exactly what it did.

**The embed text carries a node's other names (#1905).**
`yidam embed` writes them right after the label, as `(also <names>)`.
They are the node's `aliases:` and its class's `alias_properties:` values.
Only a node's first passage carries them, and a class's own aliases are not embedded.
`embed.config.json` moves to `format_version` "3" and records `"aliases": "after-label"`.

**What changes for you: an existing index must be rebuilt.**
Run `yidam embed && yidam index-build`, since `index-build` alone reuses the old text.
Until then the index still reads, and `yidam doctor` warns that it predates aliases.
`yidam index-push` refuses a remote index built before this, so push to a new one.
A corpus that declares no aliases embeds exactly the text it did.
