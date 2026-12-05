### `lint`, `propose` and `cycle` refuse a `config.toml` that does not load

**A `config.toml` that does not parse now stops `lint`, `propose`, `cycle` and `vault-status` (#2318).**
They used to run on the default settings and say nothing.

**What changes for you: a gate that passed beside a typo now fails on it.**
Run `yidam doctor --only config` and fix each key it names.
