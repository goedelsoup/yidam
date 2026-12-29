### `serve --oauth` refuses a token with a `crit` header

**A token whose header has `crit` is now answered `401` (#3017).** `crit` lists extensions a
recipient has to understand before it accepts the token. This server understands none. It used to
ignore the header, which RFC 7515 forbids.

The reason goes to stderr, as for any other refused token. It names the first extension listed.

**What to do.** Nothing, unless stderr now shows this refusal. Then have the provider issue access
tokens without `crit`.
