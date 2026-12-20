### The hooks ask the template's origin at most once a day

`yidam hook` no longer runs `git ls-remote` on every turn that changed something.
It keeps the origin's release listing in `.yidam/loop/template.releases`, which git ignores.
It asks again once that listing is a day old, and gives the read two seconds.
A stalled network cost a stop up to ten seconds of its 30 s timeout before.

A read that fails keeps the last listing, so the `template` row does not flip each turn.
`yidam due` and `yidam cycle` still read the origin live. Nothing is owed.
