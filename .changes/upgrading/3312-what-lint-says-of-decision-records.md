### `lint` reads more of a decision record

Two new checks are warnings, and an error now reads one more kind of file. A third change makes a list
shorter. After you move the pin, `yidam lint --warn` lists everything below.

**`source-decision-superseded` is a warning (#3312).** A `source:` names a decision record, and a later
record names that one in `supersedes:`. The check reads the `source:` of an edge, and of an entry in a
list that carries claims. Read the later record. If it replaces the part your claim rests on, name it in
`source:` instead. If it replaces another part, leave the edge as it is. The warning then stays.

**`supersedes-unresolved` is a warning (#3312).** A decision record has a `supersedes:` that names no
record in `.yidam/decisions/`. Write the `id:` of the record it replaces, or its file name without
`.yml`. If there is no such record, remove the name.

**`findings-malformed` now reads decision records (#3188).** It is an error, so a `yidam:` block there
that does not read fails `yidam lint`. Repair the block, or remove it. To upgrade first and repair
later, run `yidam lint --bless`, which puts the error in the baseline.

**Records that `yidam backfill` wrote are one line of `decision-uncited`, with a count (#3114).** There is
nothing to do. The line stands on `.yidam/decisions`, where each record used to have a line of its own.
A record leaves the count when something refers to it. It gets its own line again when you add a field to
it, such as `rationale:`. Every other uncited record is still named.

If a script of yours reads those findings from `yidam lint --format json`, expect a directory as the
`node` of that one. In SARIF it is a notification and not a result, because it is on no file.
