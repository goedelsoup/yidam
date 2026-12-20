### Three environment variables are renamed

| Old name | New name | Where |
|---|---|---|
| `YIDAM_VAULT_CACHE` | `YIDAM_CACHE_DIR` | the CLI's vault cache |
| `YIDAM_CONFIG` | `YIDAM_CONFIG_DIGEST` | what an elector is handed |
| `YIDAM_EDIT_ROOT` | `YIDAM_ROOT` | the web editor's server |

Each old name still works until cli/v0.33.0.
Reading `YIDAM_VAULT_CACHE` or `YIDAM_EDIT_ROOT` prints a warning on stderr that names the new one.
The new name wins when both are set.
An elector gets `YIDAM_CONFIG` beside `YIDAM_CONFIG_DIGEST`, with the same value.
An elector script should read `YIDAM_CONFIG_DIGEST` before cli/v0.33.0.

`YIDAM_CACHE_DIR` keeps the old value's meaning: the directory that holds `sha256/`.
The old name sat among a vault's own credential names, `YIDAM_VAULT_<NAME>_*`.
`yidam-edit` now also defaults `--root` to `YIDAM_ROOT`, as every CLI command does.

`YIDAM_VERSION` in `install.sh` now takes `1.2.3` or `v1.2.3` as well as `cli/v1.2.3`.

Test and CI names changed with no fallback.
`YIDAM_S3_TEST` is `YIDAM_TEST_S3`, and `YIDAM_S3VECTORS_*` is `YIDAM_TEST_S3VECTORS_*`.
`YIDAM_STS_EMULATOR_TEST` is `YIDAM_TEST_STS_EMULATOR`.
`cluster/e2e/run.sh` reads `YIDAM_E2E_CNI`, `YIDAM_E2E_RUN_SECS` and `YIDAM_E2E_STALL_SECS`.
These test switches and `YIDAM_REQUIRE_CONTRACT` now take `1`, `true`, `0` or `false`.
A value of `0` turns them off.
See [Environment variables](configuration.md#environment-variables).
