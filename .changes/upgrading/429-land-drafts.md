### A cluster can land proposals a server drafted

**This is the first half of a remote `propose`, and nothing uses it yet (#429).** `[serve] act` is
still refused off loopback. The server's half comes in a later change.

`yidam cluster land --drafts` lands the proposals waiting in a vault's `drafts/` area. It checks each
one from its commits. Then it pushes it to a new `propose/<head>`, or refuses it and records why.
`yidam cluster workflow --sweep "*/5 * * * *"` prints a `CronWorkflow` that runs it on a schedule.

Your existing workflows do not change. `cluster land` still takes `--step-output`, and now refuses
to run without either flag. On S3, the sweep needs to list the bucket under `drafts/`.
[Cluster runs](cluster-runs.md#land-what-a-server-drafted) has the permissions.
