### Vector retrieval spans installed dependencies

**`embed` and `index-build` now index each installed dependency's nodes (#2333).**
Their rows go to `.yidam/index/tonpa.arrow`, beside `corpus.arrow`.
An indexed `retrieve` ranks them with this corpus's rows.
It used to rank this corpus alone, so the keyword fallback was the wider search.

**Every `retrieve` result now carries `origin`.**
It is the package name for a dependency's node and `null` for a local one.
A vector result used to carry no `origin` key. The MCP contract is 0.49.0.

**`[index] merge_imported_index` in `tonpa.toml` now does what it says.**
It defaults to `true`. Set it to `false` to keep the index to this corpus.

**`bundle`, `index-push` and `export --format sqlite` still publish this corpus alone.**
None of them reads `tonpa.arrow`. `vault push --index` stores the directory whole.

**What changes for you: run `yidam embed && yidam index-build` on a corpus with dependencies.**
The index grows by the dependencies' nodes, and the build takes longer.
Until you rebuild, `retrieve` answers as it did before.
See [Sharing a derivation](sharing-derivations.md#what-changes-once-a-dependency-is-installed).
