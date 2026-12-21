### The old names `YIDAM_VAULT_CACHE`, `YIDAM_CONFIG` and `YIDAM_EDIT_ROOT` are no longer read

cli/v0.32.0 renamed these three variables and read the old names with a warning.
cli/v0.33.0 stops reading them, so each is now ignored without a warning.
Set `YIDAM_CACHE_DIR` where you set `YIDAM_VAULT_CACHE`.
Set `YIDAM_ROOT` where you set `YIDAM_EDIT_ROOT` for the web editor.
An elector reads the digest of its seat's declaration from `YIDAM_CONFIG_DIGEST`.
`YIDAM_CONFIG` is no longer set on an elector's process, so change any elector that reads it.
A `pass_env` entry of `YIDAM_VAULT_CACHE` no longer hands on `YIDAM_CACHE_DIR`; declare `YIDAM_CACHE_DIR` instead.
