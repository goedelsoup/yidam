### Resolution tips must name an elector and a commit

In collective repositories, `yidam lint` now reports malformed `tips:` entries under `resolution-elector-unregistered`.
Write each pending entry as `ma/<elector>@<hash>` with exactly one `@`.
Use the registered branch and the full commit ID or a unique hexadecimal abbreviation of at least four digits.
A bare hash, another branch or a moving ref cannot supply a node or edge.

Run `yidam lint --warn` to review `resolution-scope-unverifiable` findings against the original settlement.
Fetching missing commits can restore evidence for a valid tip.
Editing or deleting a later copy cannot repair a malformed original.
Preserve the original history.
