### `serve --oauth` follows a key set redirect only on the same scheme, host and port

**A redirect from `jwks_uri` is followed only when scheme, host and port are unchanged.** Before, up
to ten were followed, to any address.

Any other redirect is an error. It names the address asked, and the scheme, host and port the
redirect points at. At startup the server refuses to start. On a later fetch it writes the error to
stderr and keeps the keys it holds.

An `http` address with a username in it is refused in the `--oauth` file.

**What to do.** Nothing, unless the server now reports such a redirect. Then set `jwks_uri` to the
address the provider serves its keys at. The provider's own metadata names it.
