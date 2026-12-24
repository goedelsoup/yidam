### ChatGPT can cite a dependency's nodes on the dependency's own site

**`serve --mcp --profile openai` now cites a dependency's node where its owner publishes it (#2568).**
Before, `search` left every dependency's nodes out. Now a node whose owner declared a `public_base`
is a result, with a `url` on that site. A dependency with no base is left out and counted, as before.

`tonpa.lock` gains an optional `public_base` for each package. A bundle's `manifest.yml` carries the
same key. Neither appears where the corpus declares no base.

**What changes for you: your next `tonpa install` or `tonpa update` may change `tonpa.lock`.** It
does so once, for a dependency whose installed copy declares a base. It prints a line that names the
old and new value. Commit the lock. `tonpa verify` passes an older lock, and fails one that holds a
base its pin does not declare.

**If you publish a corpus,** declare `public_base`, then build and publish the bundle with this
release. An older bundle carries no base. See
[Let others cite your nodes](sharing-derivations.md#let-others-cite-your-nodes).

**If you use one,** what to run depends on how you declared it:

| Your dependency | Run |
|---|---|
| A bundle | `yidam tonpa update <name>`, after its owner publishes a new one |
| A path pinned with `rev` | `yidam tonpa install`, if the pinned commit declares a base |
| A live path | Nothing. It has no pin, so its nodes stay out of `search`. |

An older `yidam` reads the new lock, and drops the key if it writes the lock again.

The MCP contract is now 0.64.0. `fetch` gains `metadata.revision`: the commit a dependency's node was
read at, and null for your own nodes.
