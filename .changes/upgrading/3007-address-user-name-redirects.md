### An address with a user name or password follows redirects only on its own scheme, host and port

**A redirect is followed only on the same origin when the address has a user name or password.** An
example is `https://name:word@example.org/file.csv`. This applies to `yidam catalog fetch`, `yidam
source add` and `yidam source search`. It also applies to the bundle addresses that `yidam tonpa` and
`yidam cluster` download. Before, up to ten redirects were followed, to any address.

Any other redirect is refused, and each command says so in its own way:

- `catalog fetch` reports the address as `refused` and exits nonzero.
- `source add` and `source search` say what the pack's publisher answered.
- `tonpa` stops with an error that names the scheme, host and port the redirect points at.
- `cluster ask` records the peer as `refused`, with that reason.

An address with no user name or password follows redirects as before.

**No request sends a `Referer` header automatically.** Before, one that followed a redirect did.

**What to do.** Nothing, unless a command now reports such a redirect. Then do one of these:

- Write the final address, the one it redirects to.
- Take the user name out of the address, where the publisher does not need it.

A `tonpa` dependency given as `org/repo` has no field for a final address. With a user name in
`YIDAM_GITHUB_URL`, it is refused when its download redirects to another host. Take the user name out
of `YIDAM_GITHUB_URL` where that host does not need it.
