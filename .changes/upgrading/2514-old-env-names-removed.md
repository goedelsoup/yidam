### Three old environment variable names are no longer read

The cli/v0.32.0 release renamed three variables and read the old names with a warning.
The cli/v0.33.0 release stops reading them, and ignores them without a warning.
Set `YIDAM_CACHE_DIR` where you set `YIDAM_VAULT_CACHE`.
Set `YIDAM_ROOT` where you set `YIDAM_EDIT_ROOT` for the web editor.
An elector reads its seat's digest from `YIDAM_CONFIG_DIGEST`.
`YIDAM_CONFIG` is no longer set on an elector's process.
Change any elector that reads it.
A `pass_env` entry of `YIDAM_VAULT_CACHE` no longer hands on `YIDAM_CACHE_DIR`.
Declare `YIDAM_CACHE_DIR` instead.
