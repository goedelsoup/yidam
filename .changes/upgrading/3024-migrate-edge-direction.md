### `yidam migrate edge` refuses an edge another class authors

**A relationship the class declares `direction: in` is now refused (#3024).** The report names the class
that authors it. Before, the command changed both class files and left them contradicting each other.

- A class can declare one relationship both ways. Then only the edge it authors moves.
- The command is also refused where the class file at the old target does not parse.

**What to do.** Name the class that authors the edge. If you ran this before, read both class files the
migration record names, and correct each `target:`.
