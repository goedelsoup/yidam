### `serve --oauth` fetches the key set again once it is an hour old

**A key your provider withdraws now stops working on a running server (#3016).** The server fetched
the key set again only when a token named a key it did not hold. A withdrawn key could stay accepted
until a restart.

A key set now has a maximum age: the `max-age` in its `Cache-Control`, between a minute and an hour.
It is an hour where none is stated. The first request with a token after that fetches the set again.

If the fetch fails, the server keeps the keys it holds. It says on stderr that it is `serving on a
stale key set`, at most once a minute.

**What to do.** Nothing, if the server can reach `jwks_uri` while it runs. If it could reach it only
at startup, allow that now, or expect the line above.
