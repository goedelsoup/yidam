### `query --across` finds a class a dependency files under another name

**Nothing to change (#3097).** An answer can hold rows it did not hold before.

`yidam query --across` asked each dependency for a class by the slug you wrote. A dependency that
files the class under another slug was left out, even where it declares your word. It is now asked
by its own slug, then its label, then the names it declares with `aliases:`.

- The row shows the class its own corpus files it under, such as `company` for your `organization`.
- A `class-resolved` line says which word matched, and whether it was a label or another name.
- A word that names two of a dependency's classes chooses neither. That dependency is left out, and
  the `corpus-excluded` line names both classes.

The hint on an empty answer offers `--across` for such a dependency. It offers a run only where the
run will ask that dependency.

`class-resolved` is a new diagnostic code, so the MCP contract is now 0.69.0.

**What to look for.** A script that counts the rows of a `--across` query may count more of them.
A shared name is not proof that two corpora mean one thing.
