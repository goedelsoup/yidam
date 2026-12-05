### `doctor` names a config key nothing reads, and where each setting came from

**Two new `doctor` checks, `config` and `env` (#2243).**
Several `.yidam/config.toml` and `.yidam/tonpa.toml` tables still accept keys they do not know.
A misspelled key there was read as absent, without a word.

`config` now lists each such key with its file and line, and the nearest real key.
A file that does not parse fails, naming the line.
`env` lists the root, the caches, the fetch limits and each vault's credentials, with where each came from.

**What changes for you: `doctor --strict` fails on an unknown key.**
Run `yidam doctor --only config` and fix or remove each key it names.
A later release refuses unknown keys outright, so a key left in place will then stop every command.
See [Troubleshooting](troubleshooting.md#config-names-a-key-nothing-reads).
