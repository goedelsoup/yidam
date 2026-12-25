### `[[precedence]]` entries that preempt each other in a circle are refused

**This affects a binding whose `[[precedence]]` entries lead back to where they began (#2761).** The
shortest case is two entries, one with `a` over `b` and one with `b` over `a`. Three layers in a
ring are the same.

Such a binding used to load. Each verdict was then `preempted_by` the next, so the report named none
that you follow. Now `intersect check`, `run` and `diff` exit 2 and name the entries. A cluster step
that builds the binding's record fails too.

**A general rule with an exception on the same norm is a circle too.** Two bare layer names pair every
norm the layers share. So the narrower entry does not override the wider one:

```toml
# Refused: "follow the site, except the group on retention".
[[precedence]]
over = "group-controls"
by = "site-controls"
because = "ruling/site-custody-prevails"

[[precedence]]
over = "site-controls:rule/retention"
by = "group-controls:control/retention"
because = "ruling/group-retention-prevails"
```

**What to do.** Remove one of the entries the message names. To keep the exception, write one entry
for each norm instead:

```toml
[[precedence]]
over = "group-controls:control/custody"
by = "site-controls:rule/custody"
because = "ruling/site-custody-prevails"

[[precedence]]
over = "site-controls:rule/retention"
by = "group-controls:control/retention"
because = "ruling/group-retention-prevails"
```

A norm that either corpus adds later is then in no entry, and needs one of its own.

`intersect diff` also refuses a range where either commit holds the circle. Start the range at the
commit that removed it. `cluster workflow` still writes a step for such a binding, and the pod
fails. Run `intersect check` first. The rule is in
[RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--precedence-may-not-form-a-circle-2026-12-25).
