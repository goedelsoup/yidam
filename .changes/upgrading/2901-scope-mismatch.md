### A source pack's credential whose `host` is not the host asked now fails the fetch

**This affects a corpus whose own source pack gives an `auth` entry a `host`.** Where no entry names
the host a request asks, the request is refused. The message names both hosts. Before, the request
went out with no credential, and the answer was recorded as the source.

- `catalog fetch` skips that location and exits 1. The entry's other locations are still recorded.
- `source add` and `source search` refuse, and so do the MCP server's source tools.
- A cluster's `catalog-fetch` step fails.

A host the pack writes out in an address is still asked without a credential. The shipped `courts`
pack does this for `static.case.law`. Every `host` in `auth` must be written out in an address too. No pack the template ships is affected, and neither is a pack
with no `auth`.

**What to do.** Run `yidam source check`, and correct any `host` it says no address reaches. Then run
`yidam catalog fetch`, and read each refusal:

- Where the identifier names the wrong host, correct the identifier.
- Where the host takes the same credential, add an `auth` entry for that `host`.
- Where the host takes none, resolve it through a pack with no `auth`.
