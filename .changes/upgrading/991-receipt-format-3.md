### Every committed receipt re-records once

**Receipts are now `format_version: 3`** (#991).
The input state is hashed over JSON, and before it was hashed over YAML.
The YAML library under yidam changes in this release, and its writer gives other bytes.
So no input state recorded by an older yidam can be computed again.

**What changes for you: each step runs once more.**
`run --dry-run` and `doctor` show each format-2 receipt as stale.
They say it was recorded under format 2, and they do not say that its inputs moved.
The next `run` runs the step again and commits a format-3 receipt.
It commits even where the outputs have the same bytes.
After that, the step is fresh until something it reads changes.

**Every elector seat registers its `Config` again.**
The dispatch `Config` digest is now hashed over JSON in the same way.
`dispatch` refuses a seat whose registered `Config` is an older digest.
Write the digest from that refusal into the registry row, and commit it.

An older CLI reads a format-3 receipt as stale and runs the step again.
