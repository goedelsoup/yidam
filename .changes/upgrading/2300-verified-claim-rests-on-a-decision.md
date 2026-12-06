### A `[verified]` claim may rest on a decision record

**`verified-unsourced` no longer reports a node that reaches a decision record this corpus holds (#2300).**
A record is a file under `.yidam/decisions/`.
The rule is [RFC-0091](rfcs/0091-a-verified-claim-rests-on-a-decision-record.md).

A node reaches a record in one of four ways.
A `links:` target or a markdown link in its prose points at the record's file.
An edge's `source:` or an evidenced entry's `source:` names the record's `id:` or file stem.
A bare mention of the record does not count, and neither does a `source:` written as a path.

**What changes for you: findings can only disappear.**
The check is a warning and still is.
A node that links nothing is reported as before.

A record is not counted as a citation of any catalog entry.
`catalog-uncited`, `catalog audit` and the MCP `claims` tool's `sources` are unchanged.
The MCP contract does not move.
