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
