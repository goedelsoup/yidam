### `yidam intersect diff` reads links and values through the role

**Each layer of `intersect diff` now lists the links and values a change touched (#2341).**
`links.lost` and `links.gained` name a link in the role's relationship and direction.
A lost link says `endpoint-left`, `link-removed` or `relationship-unbound`.
A gained link says `endpoint-entered`, `link-added` or `relationship-bound`.
`values` lists a carried node whose bound property changed, with its term in the role's name.
A link whose only change is a renamed end is not listed.
Only what the binding binds is read: an unbound relationship or property never appears.
Both fields are new on a layer, so a consumer that reads only `nodes` is unaffected.
Nothing is owed on upgrade. See [RFC-0085](rfcs/0085-a-change-is-read-at-two-revisions.md).
