### `lint` fails on a file yidam does not read

**`file-not-read` is an error (#3332).** yidam reads a node, a class file and a decision record by name and
place. It used to skip any other file under `.yidam/corpus/` or `.yidam/decisions/`, and `yidam lint` passed.
Now each such file fails it, if git tracks the file. A corpus that has none needs no change.

After you move the pin, `yidam lint --warn` lists the files. Each message says which rule the file missed.

The repair depends on the file:

| File | Repair |
|---|---|
| `concept/two.yaml` or `concept/two.YML` | Rename it to `two.yml` |
| A node as Markdown, `concept/two.md` | Write it as YAML, in `two.yml` |
| A node outside a class, `corpus/two.yml` | Move it to `corpus/<class>/two.yml` |
| A class file as `thing.ont.yaml`, or inside a class directory | Make it `.yidam/corpus/thing.ont.yml` |
| A decision record as `x.md`, or in a subdirectory | Make it `.yidam/decisions/x.yml`, as YAML |
| An image, a PDF or any other attachment | Register a source in `.yidam/catalog/`. Keep anything else outside `.yidam/` |
| A symbolic link | Put the file itself in its place |

These files are allowed:

- `README.md`, `.gitkeep`, `.gitignore` and `.gitattributes`, at any depth.
- `ACTIONS.md` in the directory of a class.
- `universal.yml` and `corpus.toml` directly in `.yidam/corpus/`.

Rename with git, because `yidam rename` takes only a node that yidam already reads:

```sh
git mv .yidam/corpus/concept/two.yaml .yidam/corpus/concept/two.yml
yidam lint
```

**Links to the file need the new name too.** The second command names each link in a node that still has
the old one, as `dangling-edge`. It names a link in prose as `broken-prose-link`.

Expect other findings on a file you repair. Every check now reads it for the first time.

To upgrade first and repair later, run `yidam lint --bless`. It puts the errors in the baseline. After
you repair a file, run it once more, because its entry is then stale.
