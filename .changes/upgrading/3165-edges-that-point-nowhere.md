### `lint` fails on an edge that points nowhere

Two new checks are errors, and one is a warning. Each reports a fault that `yidam lint` used to pass.
A corpus that has none of them needs no change.

**`edge-target-unknown-class` is an error (#3165).** A class declares an edge, and no class has the name
in its `target:`. Correct the name, add the class, or remove the entry.

**`edge-leaves-the-corpus` is an error (#3255).** A node's `links:` entry names a file that exists, but
outside `.yidam/corpus`, `.yidam/catalog` and `.yidam/decisions`. Nothing ever followed such a link. `yidam graph-check` fails on
it too, with `link leaves the corpus`. The repair depends on what the file is:

- A node of another corpus: name it under [`cites:`](anatomy-of-a-tag.md#foreign-citation), and remove the link.
- Any other file: remove the link, and link to the file from the node's prose.

**`reference-unresolved` is a warning (#3255).** A `references:` entry such as `node/concept/low-flow` names
a node that this corpus does not have. Write its present id, or remove the entry. The check reads only
entries of kind `node`, with no `@<revision>` and no corpus name.

After you move the pin, `yidam lint --warn` lists all three.

To upgrade first and repair later, run `yidam lint --bless`. It puts the errors in the baseline. The baseline
does not cover `yidam graph-check`, so repair each link that leaves the corpus before you upgrade.

**A link that only the receiving class declares is no longer reported (#3169).** Say `gage` declares
`measured-by` with `target: concept` and `direction: in`, and `concept` does not. `only-instance-of` told a
concept that it could write the link. Then `unlicensed-edge` or `edge-target-class` reported the link. Now
neither does, and `yidam fit` does not count it. You can remove an entry you added to `concept` only to
quiet them.

If your baseline lists one of those links, `yidam lint` fails after you move the pin. It says the baseline is
stale, and names each entry. Run `yidam lint --bless` once, and commit the file.
