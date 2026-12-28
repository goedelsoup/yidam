### An address with a user name follows redirects only on its own scheme, host and port

**A redirect is followed only on the same origin when the address asked has a user name in it.** An
example is `https://name:word@example.org/file.csv`. This applies to `yidam catalog fetch`, `yidam
source add` and `yidam source search`. It also applies to the bundle addresses that `yidam tonpa` and
`yidam cluster` download. Before, up to ten redirects were followed, to any address.

`catalog fetch` records any other redirect under `refused` on the entry and exits nonzero. `tonpa` and
`cluster` report an error that names the scheme, host and port the redirect points at. An address
with no user name follows redirects as before.

**No request sends a `Referer` header.** Before, a request that followed a redirect sent one.

**What to do.** Nothing, unless a command now reports such a redirect. Then write the final address,
the one it redirects to.
