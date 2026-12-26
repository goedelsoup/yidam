### A source pack that does not say which host its credential is for is refused by the fetch

**This affects a corpus whose own source pack has an `auth` entry with no `host`.** The credential
is now sent only where every address in the pack names one host, written out. Otherwise
`catalog fetch`, `source search`, `source add` and the MCP server's source tools refuse the
request. `source check` refuses the pack as well, now also where an address takes its host from the
identifier, as `https://{host}/…` does. No pack the template ships is affected.

Before this, such a credential went to any host an identifier named.

**What to do.** Run `yidam source check`. For each entry it names, write the host beside `env`:

```toml
auth = [{ env = "TRACKER_TOKEN", header = "Authorization", host = "acme.example.net" }]
```

Where several tenants take one credential, write one entry for each `host`.

Replace the credential if an identifier you did not write was fetched, added or resolved through
such a pack. That includes one an MCP client passed to `resolve_source`.

**A credential that names its `host` could leak too.** That took a pack whose host comes from the
identifier, and a `pattern` that admits a backslash, as `\S+` does. An identifier such as
`evil.example\@acme.example.net/…` sent the credential to `evil.example`. That is fixed.
Replace such a pack's credential on the same terms.
