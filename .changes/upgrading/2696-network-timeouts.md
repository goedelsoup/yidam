### A request to a remote that never answers now fails instead of waiting

**This affects anything that reaches S3, S3 Vectors, STS or the GitHub App API (#2696).** Those
requests had no time limit. They now fail with an error that says they timed out:

| Request | Limit |
|---|---|
| S3, for a vault or a draft | 10 s to connect, then 30 s with no bytes moving |
| S3 Vectors | 5 s to connect, 15 s in all, or 120 s for a batch a push writes |
| STS, for a web identity | 3 s to connect, 5 s in all |
| GitHub, for a GitHub App token | 10 s to connect, 30 s in all |

A large vault transfer is not cut short while bytes are moving. S3, S3 Vectors and STS requests are
retried as before.

**`yidam serve --http` answers its probes during a tool call.** `/healthz` and `/readyz` used to
wait for the call. Tool calls still run one at a time.

**What to do.** Nothing, unless a store of yours is slower than this. Then the command that reaches
it reports a timeout, and the store or the path to it needs attention.
