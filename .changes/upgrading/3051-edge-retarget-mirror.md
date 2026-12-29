### `migrate edge` removes the mirror at the old target

**Nothing to change (#3051).** It matters only if a class declares an edge `direction: in`.

A class may say from its own end that another class authors an edge to it. That is a mirror.
`yidam migrate edge` rewrote the mirror at the old target to name the new target as the author.
No class declared that, so the mirror was false.

The mirror is now removed, and its text is kept in the migration record. The dry run says so in a
sentence. It also says where the new target declares no mirror. A mirror is optional, and the
command writes none.

The instances are treated as before. Each link that still lands on the old target is listed.
`yidam lint` reports the same links until you re-point or drop them.

A class file whose `edges:` is not in block style is now refused, with nothing written.

**What to look for.** An earlier `yidam migrate edge` may have left a false mirror in a class
file. It names a class that does not author the edge. Remove it by hand.
