### `propose` no longer says the gate passes when it fails

**Nothing to do (#2922).** With nothing to draft, `yidam propose` said that no finding is failing the
gate. It said so even where one failed and a question already stood. It now says that the gate is failing.

A class file holds one question for each check. Where that question is about another finding, the run
lists the one that fails, and names the question. In `--format json` it is a row in `skipped`.
