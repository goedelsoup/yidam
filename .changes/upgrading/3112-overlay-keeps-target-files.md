### Bootstrap after `yidam overlay` keeps the repository's own files

**Nothing to do (#3112).** Step 3 of the bootstrap skill gave an overlaid repository the
instructions written for a fresh clone. It said to overwrite `README.md` and `.gitignore`, and
to delete `.github/workflows/`. What changes:

- A path `git ls-files` names is kept. The step appends the scaffold's blocks and lines to it.
- The scaffold's workflows are added beside the repository's own. A name already taken is left.
- The overwrite and the directory replacement now say they are for empty-repo mode.

A repository already bootstrapped is not touched. The change reaches the next `yidam overlay`.
