### `doctor --remote` names the key exchange each S3 vault negotiates

`yidam doctor --remote` adds one check, `vault-kx`. It opens a TLS handshake to each `s3://` vault.
It reports the group negotiated: `X25519MLKEM768` is the hybrid, and `X25519` is a classical fallback.
It is always `ok`, so no exit code changes and `--strict` is unaffected.
Without `--remote` the check reads `skip`, and `doctor` still makes no network call.
