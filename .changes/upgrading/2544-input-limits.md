### Input from other people is held to a size

**yidam now limits a dependency bundle, a fetched document, a PDF and a request body (#2544).**
Each had no limit, so a small hostile input could fill memory or disk, or never finish.
The [threat model](threat-model.md#limits) lists every limit.

**What changes for you: a source larger than 1 GiB is refused until you raise the limit.**
Set `YIDAM_FETCH_MAX_BYTES` to the number of bytes to allow, where `catalog fetch` runs.
The pages of a paged source may hold a quarter of that together.

**A bundle that unpacks to more than 1 GiB is refused, with no setting to raise it.**
A request body past 1 MiB gets `413` from `serve --http`.
A PDF that takes more than 120 seconds to read is reported as not read.

`serve --bundle` now ignores a `config.toml` in the bundle. `yidam bundle` never wrote one.
