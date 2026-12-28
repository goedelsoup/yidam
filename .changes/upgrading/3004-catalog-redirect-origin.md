### A credentialed fetch follows redirects only on the same scheme, host and port

**A redirect is followed with a pack's `auth` only when scheme, host and port are unchanged.** This
applies to `yidam catalog fetch`, `yidam source add` and `yidam source search`. Before, only the host
was compared. A default port written out, as in `https://example.org:443`, is the same port.

Any other redirect is refused, as one to another host already was. `catalog fetch` records its
status under `refused` on the entry and exits nonzero. A request with no credential follows
redirects as before.

**What to do.** Nothing, unless a fetch now reports such a redirect. Then write the address it
redirects to in the pack. An `http` address that moved to `https` is the usual case.
The refusal does not print the address redirected to, so look it up at the publisher.
