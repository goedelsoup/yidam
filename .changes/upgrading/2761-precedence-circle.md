### `[[precedence]]` entries that preempt each other in a circle are refused

**This affects a binding whose `[[precedence]]` entries lead back to where they began (#2761).** The
shortest case is two entries, one with `a` over `b` and one with `b` over `a`. Three layers in a
ring are the same.

Such a binding used to load. Each verdict was then `preempted_by` the next, so the report named none
that you follow. Now `intersect check`, `run` and `diff` exit 2 and name the entries. A cluster step
that builds the binding's record fails too.

**What to do.** Remove one of the entries the message names. A bare layer name covers every norm in
that layer. To follow one layer on some norms and the other on the rest, name the norms:

```toml
[[precedence]]
over = "group-controls:control/retention"
by = "site-controls:rule/retention"
because = "ruling/site-retention-prevails"

[[precedence]]
over = "site-controls:rule/custody"
by = "group-controls:control/custody"
because = "ruling/group-custody-prevails"
```

`intersect diff` also refuses a range whose older commit holds the circle. Start the range at the
commit that removed it. The rule is in
[RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--precedence-may-not-form-a-circle-2026-12-25).
