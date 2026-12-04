### `yidam-core` reads YAML through its own `yaml` module

**`yidam-core` 0.19.0 adds `yidam_core::yaml`, and five public items now name its types (#991).**
Nothing is read or written differently, because the same parser and emitter sit underneath.
A corpus, a receipt and every report are byte for byte what they were.

A released binary needs nothing from you.

**What changes for you: only Rust code of your own that depends on `yidam-core`.**
`CorpusLink.claim_tag` holds a `yaml::Value`.
`CorpusInstance.properties` and `CorpusInstance.extra` hold a `yaml::Mapping`.
`alias::shape` and `alias::alias_verdicts` take the same two types.
Where your code touches those, write `yidam_core::yaml::` in place of `serde_yaml::`.
The types keep their method names, so nothing else in that code moves.
