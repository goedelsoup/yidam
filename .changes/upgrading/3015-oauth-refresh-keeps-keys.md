### `serve --oauth` keeps its keys when a new key set has none it can use

**Nothing to do (#3015).** The server fetches the key set again when a token names a key it does not
hold. A new set with no signing key for the configured `algorithms` used to replace the keys held.
Every token was then answered `401` until a later fetch succeeded or the server restarted.

The server now keeps the keys it holds and says why on stderr. An empty set is kept out as before,
and stderr now gives the same reason for both.
