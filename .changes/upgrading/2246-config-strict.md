### `config.toml` and `tonpa.toml` refuse a key they do not know

**Every table in both files now refuses an unknown key (#2246).**
A misspelled key used to read as absent, so the feature it meant to set stayed off.

**What changes for you: an unknown key now stops every command that reads the file.**
Before upgrading, run `yidam doctor --only config` on the release before this one.
Fix or remove each key it names.
See [Troubleshooting](troubleshooting.md#config-names-a-key-nothing-reads).
