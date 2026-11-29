### `import notes` drafts nodes from a folder of Markdown notes

**`yidam import notes <dir> --class <class>` reads linked Markdown notes (#1675).**

Each note becomes a draft node of the one class, named by its file stem.
Each `[[wikilink]]` is left in the body as its text.
A link to another note, or to an existing node, also becomes an edge.
Every edge has the relationship `untyped-wikilink`, so `lint` names it to type.
A link to nothing is reported by note and line, and gives no edge.
No claim is tagged, and frontmatter is not carried into the node.
The nodes are committed on a `propose/import/…` branch, not the checkout.
Each refused note is named, with its reason, and the exit is nonzero.
Nothing changes for a corpus that does not run it.
