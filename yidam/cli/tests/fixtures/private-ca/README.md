# A private CA that vouches for loopback only

`ca.pem` is a self-signed P-256 certificate authority, and `leaf.pem` is the one certificate it
signed: `CN=127.0.0.1`, with `127.0.0.1` as its only subject alternative name, for server
authentication. `leaf.key` is the leaf's PKCS#8 key. Both certificates run to 2126. The CA's own
key was deleted once the leaf was signed, so nothing else can ever chain to `ca.pem`.

They stand for a deployer's internal CA: one the operating system's trust store does not hold
and an operator adds by naming it in `SSL_CERT_FILE`. `tests/suite/serve_http.rs` serves a key
set over TLS with the leaf and starts `serve --oauth` against it twice, with `SSL_CERT_FILE`
naming `ca.pem` and without. The first must start and the second must refuse, which is the
claim that every outbound client loads the native roots (#2212): a private CA that works today
keeps working.

Committed rather than generated per run because nothing in the build makes a certificate.
