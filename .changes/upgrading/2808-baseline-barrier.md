### The web editor says when a broken lint baseline stops it judging

**This affects the web editor, and a client that sends `$/yidam/barrier` to `yidam serve --lsp`
(#2808).** Where `.yidam/lint-baseline.yml` does not load, no change is judged.

| What you see | Before | Now |
|---|---|---|
| The answer to `$/yidam/barrier` | `null`, as for a change that was judged | It is refused with `-32603`, and the message says why |
| The web editor's page | A clean node, or the last findings | *Not judged*, with the reason |

A change whose check panicked was already refused with that code. An editor still gets the one
`window/showMessage`.

**The web editor also tells a page when another page's change alters its findings (#2815).** Two
drafts with one label are an example. Before, the page kept its earlier verdict until you edited it.

**What to do.** Nothing, unless a script of yours sends `$/yidam/barrier`. It must take an error as
"not judged", and not as a clean result.
