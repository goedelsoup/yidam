### A bare layer name in `[[precedence]]` preempts only the same norm

**This affects a binding with a `[[precedence]]` entry that names a layer alone on either side
(#2769).** An entry that names a norm on both sides means what it did.

Such an entry used to preempt a verdict wherever any norm of the other layer judged the node. The two
norms could be about different things. Now it pairs norms by name. `group-controls:control/retention`
is preempted by `site-controls:rule/retention`, and by no other norm of that layer. The name is the
id without its class. Where one side names a norm, the bare side stands for the norm of that name.

**A run can now fail that passed.** With `fail_on_violated = true`, a violation that only an unrelated
norm preempted is counted. `intersect run` then exits 1 and lists it in `violations`. In any binding,
fewer verdicts and quantities carry `preempted_by`, and `overlaps` can list more norms.

**An entry can now do nothing.** Two layers may share no norm name. `intersect run` and `check` then
warn on stderr that the entry preempts nothing. The warning changes no exit status.
An entry that pairs some norms and not others does not warn. Names must match exactly, by case and by
separator, so `Retention` is not `retention`. Look for the unpaired norms in `overlaps`.

**What to do.** Run `intersect run` on each binding with such an entry, and read `violations`,
`overlaps` and any warning. To keep the old behaviour for two norms, write one entry that names both:

```toml
[[precedence]]
over = "group-controls:control/holding-ceiling"
by = "site-controls:rule/custody-limit"
because = "ruling/site-limit-prevails"
```

An old bare entry equals one such entry for each pair of norms. Write only the pairs that ask the same
question.

A record landed with `--land` is not reported as stale, because no file it rests on changed. Run
`intersect run <name> --land` again to bring it up to date. The rule is in
[RFC-0079](rfcs/0079-rules-read-another-corpus-through-a-role.md#amendment--a-bare-layer-name-pairs-norms-by-name-2026-12-25).
