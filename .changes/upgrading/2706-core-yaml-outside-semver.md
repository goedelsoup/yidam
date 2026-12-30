### `yidam-core` 0.27.0 no longer promises anything about its `yaml` and `frontmatter` modules

**Nothing to do for a corpus (#2706).** No `yidam` command, file or output changes.

**Breaking for a Rust program that reads YAML through `yidam-core`.** The Rust SDK is
`yidam-core` 0.27.0. Two of its modules are now outside the crate's version promise:

- `yidam_core::yaml`, the YAML reader and its `Value`, `Mapping` and `Number`;
- `yidam_core::frontmatter`, which finds a header's fences.

Both are the `yidam` CLI's own library. They are in the crate because the CLI's publish needs them.
No TypeScript or Python SDK has either one.

What changes for you:

- Your code still compiles against 0.27.0. No item was removed or renamed in this release.
- Both modules are `#[doc(hidden)]`. The crate's pages on docs.rs no longer list them.
- The crate's semver check no longer reads them.
- Any later release may change or remove an item in either module. A patch release may too.

If you call either module, pin the crate exactly: `yidam-core = "=0.27.0"`. Read the notes of
each release before you move the pin.

Every other module keeps its promise, and a breaking change there still takes a minor.
A field such as `CorpusInstance::extra` holds a `yaml::Mapping`. The field is covered.
The methods of `Mapping` are not. Read such a field through `to_json()` to stay on covered ground.

We do not know whether anyone outside this repository reads YAML through this crate.
If you do, say so in an issue: that is what would reopen the decision.
