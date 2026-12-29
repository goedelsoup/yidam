### `yidam due` can follow a corrected source past the nodes that cite it

**Nothing to do (#2874).** The `superseded` clock lists the nodes citing a source that changed.
Once each was committed to, it read `ok`. A conclusion resting on one of those nodes was never
named.

Name the relationships that carry support, and the clock lists those conclusions too:

```toml
[due]
superseded_after = 14
rests_on = ["depends-on"]
```

Each line gives the path back to the source. A node stays listed until a commit touches it with or
after the node it rests on. `--strict` fails while one is listed. JSON carries the rows under
`dependents`, in `yidam due` and `yidam cycle`.

**Setting it can list old work.** A conclusion left alone since an earlier correction is owed at
once. Name one relationship first and read the count.

**Set it once every reader has this release.** An older binary refuses a config holding the key.
Without the key, the report is unchanged. See
[`[due] rests_on`](configuration.md#due-rests_on).
