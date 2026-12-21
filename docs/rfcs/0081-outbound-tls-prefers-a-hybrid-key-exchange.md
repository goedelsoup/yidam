# RFC-0081 — Outbound TLS prefers a hybrid post-quantum key exchange

- **Status:** Implemented
- **Track:** I64
- **Relates to:**
  - #2209 (nothing states yidam's post-quantum posture), which this answers.
  - RFC-0023 (remote vaults). Its dependency argument turned down `aws-lc-sys` for needing
    CMake, and its open questions leave encryption at rest to the operator. This RFC re-reads
    the first (§5) and leaves the second standing (§6).
  - RFC-0029 (the write tier) and #427, the OAuth resource server. Its JWKS fetch is one of
    the seven clients in §2; its signature algorithms are out of scope (§7).
  - RFC-0048 (source packs), for the rule that no configuration can turn TLS verification
    off. Nothing here adds a switch that weakens a connection.
- **Versioning layers touched:**
  - **CLI.** No command, flag, check or config key. One internal constructor replaces seven
    call sites, and the dependency set of the default build grows (§4).
  - **Reports, MCP contract, SDKs, parity, class schema, prelude.** None.
  - **The bump.** Patch for the CLI when Phase 1 lands. A derived repository owes nothing.
- **Downstream reference case:**
  - The hosts yidam's own clients reach, probed on 2026-12-04 with OpenSSL 3.6.3 offering
    only `X25519MLKEM768` (§3). Seven of nine negotiate it; `api.github.com` and `github.com` turn it down.

## Summary

Every TLS session yidam opens uses a classical key exchange, because the one crypto provider
compiled in has no post-quantum algorithm. A session recorded today can be decrypted by
whoever later holds a large quantum computer. This RFC states the posture: outbound TLS
prefers the hybrid group `X25519MLKEM768` and falls back to a classical group where the
server has none. It names the provider route, records what was measured, and says what stays
out. It ships no code.

## Problem

### Nothing chooses a key exchange

Seven clients are built with a default `reqwest::Client::builder()`:

| Site | Peer |
|---|---|
| `yidam/cli/src/vault/s3.rs` | S3 |
| `yidam/cli/src/vault/web_identity.rs` | STS |
| `yidam/cli/src/s3vectors/transport.rs` | S3 Vectors |
| `yidam/cli/src/cmd/catalog/transport.rs` | catalog hosts |
| `yidam/cli/src/cmd/tonpa/install.rs` | bundle hosts |
| `yidam/cli/src/cmd/serve/oauth.rs` | the issuer's JWKS endpoint |
| `yidam/cli/src/cmd/cluster/github_app.rs` | the GitHub API |

None sets a TLS option. `yidam/cli/Cargo.lock` holds rustls 0.23.46 with `ring` 0.17.14 as
its only provider, and no call to `CryptoProvider::install_default` exists in the tree. rustls
picks `ring` because nothing else is compiled in. `ring` implements no ML-KEM, so the groups
offered are X25519 and the NIST curves.

### What that exposes

The threat is narrow and it is about confidentiality. An observer who records a session now
can keep it and recover the session keys once Shor's algorithm is practical against X25519.
What crosses these sessions is the content of a vault: source PDFs, embeddings, the vector
index. For a corpus whose `audience` is not public, that content has a useful life measured
in years.

Authentication is a different case. A signature forged in the future cannot reach back into
a session that has ended, so certificates, JWTs and commit signatures are not exposed to
recording. They are deferred (§7).

### What is not there to change

A reader arriving with "post-quantum encryption" may expect an algorithm to swap. There is
none. The vault encrypts nothing: a blob is stored as its plaintext under its SHA-256
(`yidam/cli/src/vault/cas.rs`), and RFC-0023 says of encryption at rest that it is "the
operator's". `serve --http` binds a plain TCP listener and RFC-0029 puts TLS in front of it.
SigV4 is an HMAC and SHA-256 keeps 128 bits against Grover, so neither needs a successor.

## Proposal

### 1. The posture, in one sentence

A connection yidam opens offers `X25519MLKEM768` first, completes with a classical group when
the server does not have it, and never fails for want of it.

Hybrid, not ML-KEM alone: the session key is derived from both shared secrets, so the session
is at least as strong as X25519 even if the ML-KEM half is later found wanting. That property
carries weight in §4.

### 2. One constructor

A single function builds every outbound client. It takes what the seven sites vary today, a
timeout and a redirect policy, and it owns what they must share: the crypto provider, built
once and passed with `use_preconfigured_tls`, and the root store. The seven call sites become
callers. A gate under `tests/gates/` holds the count: `reqwest::Client::builder` appears in
one file.

The provider is constructed explicitly. Leaving rustls to infer it from the features compiled
in is what makes today's choice invisible, and it panics the day a second provider enters the
graph through a dependency.

### 3. What the peers do today

Probed 2026-12-04, client offering `X25519MLKEM768` alone:

| Host | Result |
|---|---|
| `s3.us-east-1.amazonaws.com` | negotiated |
| `sts.amazonaws.com`, `sts.us-east-1.amazonaws.com` | negotiated |
| `s3vectors.us-east-1.api.aws` | negotiated |
| `objects.githubusercontent.com`, `release-assets.githubusercontent.com` | negotiated |
| `huggingface.co` | negotiated |
| `api.github.com`, `github.com` | handshake failure (alert 40) |

So the vault, STS and S3 Vectors paths gain the property the day the client offers the group.
The GitHub App path does not, whatever yidam does, and that is why the fallback in §1 is a
requirement and not a courtesy. One region was probed. An S3-compatible store behind
`endpoint` is whatever its operator runs.

### 4. The provider: keep `ring`, add one hybrid group

rustls 0.23 lets a caller assemble a `CryptoProvider` from parts. The proposal keeps `ring`
for every cipher suite, signature and classical group, and prepends one `SupportedKxGroup`
that implements `X25519MLKEM768` as RFC 10024 defines it: ML-KEM-768 from the RustCrypto
`ml-kem` crate, X25519 from `ring`, the two secrets concatenated in the order the RFC fixes.

Measured against the alternatives on 2026-12-04:

| Route | State | C in the build |
|---|---|---|
| `ring` + a hybrid group over `ml-kem` 0.3.4 | this proposal | `ring` only, as today |
| `rustls-rustcrypto` 0.1.0-pre.0 | pre-release; no ML-KEM dependency, so no hybrid group | none |
| `aws-lc-rs` as the provider | first-party in rustls, `prefer-post-quantum` feature | `aws-lc-sys` 0.47.0 beside `ring` |

What the proposal costs, stated plainly:

- **`ml-kem` has never been independently audited.** Its README says so in those words. The
  hybrid construction bounds the damage: a flaw in the ML-KEM half leaves the session at
  X25519 strength, which is where it is today. The crate is pure Rust, so the flaw cannot be
  a memory-safety one.
- **The glue is ours.** One module, the key-share encoding and the combiner, held to the
  RFC 10024 test vectors and to an interoperability test against a live AWS endpoint. rustls's
  own `aws-lc-rs` module is the reference to read it against.
- **`ml-kem` asks for Rust 1.87.** The workspace is at 1.89.

Whether rustls 0.23.46's key-exchange traits carry everything a third-party hybrid needs,
including the reuse of the X25519 share when a server picks the classical group, is to be
confirmed in the implementation's first commit and not assumed from this text. The amendment of 2026-12-21 on #2213 below records that they do.

### 5. The fallback route, and when to take it

If §4 fails its first commit, or `ml-kem` is found broken in a way the hybrid does not bound,
the default provider becomes `aws-lc-rs`. It is not an opt-in feature: a property that only
some builds have is one no operator can rely on.

RFC-0023 turned `aws-lc-sys` down because its build needed CMake. The aws-lc-rs documentation
now lists a C compiler as the only requirement for a non-FIPS build on the Linux and Apple
targets, with CMake "never" required. That would make it the same kind of dependency as
`ring`: vendored C that `cc-rs` compiles with the cross-compiler `release.yml` already
installs. It had not been built on this repository's matrix when this was written; the
amendment of 2026-12-21 below records that it has. Taking it amends RFC-0023's dependency section, the TLS comment in
`yidam/cli/Cargo.toml`, `deny.toml` and `tests/gates/feature_split.rs`, and it leaves `ring`
in the graph for JWT work until that moves too.

### 6. Encryption at rest stays the operator's

This RFC does not propose that the vault encrypt. It records the shape a later RFC would have
to argue, so that the question is not reopened from nothing:

- an encrypting wrapper over `trait Store` (`yidam/cli/src/vault/store.rs`), so both backends
  gain it;
- hybrid recipients, with private keys read from the environment as `creds.rs` reads
  credentials, and never from committed config;
- an envelope with a version field, which a plain blob does not have;
- a decision on what the content address hashes. A hash of the plaintext tells anyone who can
  list the store which known files it holds; a hash of the ciphertext ends deduplication
  across recipients.

That is a new capability with key custody attached, and it is a reversal of a position
RFC-0023 took on purpose. S3's own server-side encryption already uses a symmetric cipher, to
which the quantum threat does not apply in the same way.

### 7. Reporting

`doctor` says nothing about a connection's key exchange today, and RFC-0023's rule applies:
unknown is not proof of protected. Phase 1 may report the negotiated group for each vault it
reaches, as a fact and not a verdict. Whether it does is an open question below.

## What this does not touch

- **JWT verification.** RS256 and ES256 are what issuers publish. An ML-DSA entry in the
  allowlist is one line when an issuer offers it, and nothing before then.
- **Commit signing and elector attestation** (RFC-0012). The algorithm is the signer's SSH
  key type and git's to verify.
- **Release provenance.** Sigstore's and GitHub's.
- **The model download.** fastembed reaches Hugging Face through `ureq` with its own rustls
  configuration, and `ort-sys` downloads at build time. Neither goes through §2's constructor.
  The content is public model weights.
- **`serve --http`.** It has no TLS server. The proxy in front of it negotiates what it
  negotiates.
- **Content addressing and SigV4.** SHA-256 and HMAC-SHA-256 stand.

## Migration & compatibility

Nothing for a derived repository to do. No config key is added and none is read differently.
A connection to a server without the hybrid group completes as it does now. The first
`ClientHello` grows by about 1.2 kB, the size of an ML-KEM-768 encapsulation key; a middlebox
that mishandles a hello split across packets would surface as a connection failure, and that
is the one regression to watch for on release.

## Alternatives considered

- **Do nothing until rustls or `ring` ships it.** `ring` 0.17.14 has no ML-KEM, no release that
  adds it was found, and rustls 0.24 is at `0.24.0-dev.3`. Waiting has no date, and
  recording has already started.
- **An opt-in cargo feature.** Keeps the default build untouched and leaves every released
  binary classical. Declined for the reason in §5.
- **`rustls-rustcrypto` as the whole provider.** Removes `ring`'s C as well. It is a
  pre-release, it carries the same unaudited warning across every primitive and not one, and
  it has no hybrid group to offer.
- **ML-KEM alone, no X25519.** Smaller hello, and the session then rests entirely on the
  unaudited half. Declined.
- **Encrypt the vault instead.** Answers a different threat, a reader of the store, and
  leaves every recorded session as it is.

## Open questions

- **Does a classical fallback get reported?** Answered on 2026-12-21: yes, as a fact, never a
  warning (amendment below). Silent fallback is what browsers do. A line in `doctor` per vault
  is cheap and is the only way an operator learns their store has no hybrid group.
- **Is one unaudited crate acceptable in the handshake path?** §4 argues the hybrid bounds
  it. An elector may weigh that differently, and §5 is the answer if so.
- **Does the `aws-lc-sys` build hold on the release matrix without CMake?** Answered on
  2026-12-21: yes, on all six rows (amendment below).
- **Binary size and package count.** Answered on 2026-12-21 (amendment below).

## Amendment, 2026-12-21: the fallback route, measured (#2214)

§5 and the last two open questions rested on an unbuilt claim and two uncounted routes. Both
are now counted. No route is chosen here: this records what the fallback costs, so that §4's
first commit and the elector have the number in front of them.

### What was run

- **The `aws-lc-rs` route.** Branch `scratch/2214-aws-lc-rs`, never merged: `rustls` takes
  `aws-lc-rs` and `prefer-post-quantum` in place of `ring`, `reqwest` takes
  `rustls-tls-native-roots-no-provider`, and `outbound.rs::provider()` names
  `rustls::crypto::aws_lc_rs::default_provider()`. `release.yml` was dispatched once on it, run
  [50859427336](https://github.com/goedelsoup/yidam/actions/runs/50859427336). A branch
  dispatch builds the six matrix rows and packs the spec asset; `publish`, `tap` and `image`
  are gated on a `cli/v*` tag and were skipped.
- **The `ring` + `ml-kem` route.** A local scratch commit on top of `main` adds `ml-kem` with its
  `getrandom` feature and runs one keygen, encapsulate and decapsulate from `provider()`, so
  that a release build links the whole algorithm. It carries none of §4's glue (the key-share
  encoding, the combiner), so its size is a **lower bound** for that route and its package
  count is exact.
- **Baseline.** `main` at `eb3c6084`, `ring` only.

### Does `aws-lc-sys` build on the matrix?

| Matrix row | Runner | Result | Build step |
|---|---|---|---|
| `aarch64-apple-darwin` | macos-26-arm64 | built | 9m 52s |
| `x86_64-apple-darwin` | macos-26-arm64 | built | 8m 07s |
| `x86_64-unknown-linux-gnu` | ubuntu-24.04 | built | 6m 22s |
| `aarch64-unknown-linux-gnu` | ubuntu-24.04 | built, cross-compiled | 6m 40s |
| `x86_64-unknown-linux-gnu`, keyword | ubuntu-22.04 | built | 4m 39s |
| `aarch64-unknown-linux-gnu`, keyword | ubuntu-22.04 | built, cross-compiled | 3m 14s |

All six built with the toolchain the workflow installs today: the `gcc-aarch64-linux-gnu`
package and the `CC_aarch64_unknown_linux_gnu` the aarch64 rows already set, and nothing added.
No row needed NASM, a different cross toolchain or a change to `release.yml`. The cargo
resolver chose `aws-lc-rs` 1.18.1, which takes `aws-lc-sys` 0.45.0, not the 0.47.0 §4's table
names; 0.45.0 is what was built.

What this does and does not show. The `cmake` crate is compiled on every row, because
`aws-lc-sys` lists it as a build dependency, but the `cmake` program is not run on the `cc-rs` path: `build.rs`
takes its `cc-rs` path unless the build is FIPS, has no assembly, uses a sanitizer or has no
prebuilt bindings for the target, and falls back to CMake only then. Whether the hosted
runner images carry CMake was not checked, so the green rows alone do not prove it went unused. The
local build does: `aarch64-apple-darwin` release built on a machine with neither `cmake` nor
`nasm` on its `PATH`. **RFC-0023's claim that `aws-lc-sys` needs CMake no longer holds for the
non-FIPS, non-Windows build this matrix makes**, and it was written against 0.42.0.

### Package count and size

Packages are unique `name vX.Y.Z` pairs from `cargo tree --locked -e normal --prefix none`,
the default feature set, counted as RFC-0023 counted. The size is a `--release --locked` build
of `aarch64-apple-darwin` on one machine at one commit.

| | Packages | Added | With build edges | Binary | Added |
|---|---|---|---|---|---|
| `main`, `ring` | 295 | | 305 | 63,109,584 B | |
| `ring` + `ml-kem` 0.3.7 | 302 | +7 | 312 | 63,217,616 B | +108,032 B (+0.17%), lower bound |
| `aws-lc-rs` 1.18.1 | 297 | +2 | 311 | 65,131,712 B | +2,022,128 B (+3.20%) |

- **`ring` + `ml-kem`** adds seven packages (`ml-kem`, `kem`, `module-lattice`, `sha3`,
  `keccak`, `shake`, `sponge-cursor`) and moves one, `ctutils`, from 0.4.5 to 0.4.9. All are
  pure Rust. `ml-kem` resolved to 0.3.7, not 0.3.4.
- **`aws-lc-rs`** adds `aws-lc-rs` and `aws-lc-sys` to the normal graph, and `cmake`, `dunce`,
  `fs_extra` and `jobserver` to the build graph. **`ring` does not leave.** `serve-http` and
  `github-app` name it for RS256, `rustls-webpki` depends on it, and `fastembed`'s `ureq`
  switches on rustls's `ring` feature. The route compiles two crypto libraries side by side,
  which is why `provider()` has to keep naming one.
- **The matrix's own sizes agree.** Against the `cli/v0.31.0` assets, the compressed tarballs of the scratch run are 1.0 to 1.3 MB larger on every row. That baseline is a release a week older than `main`, so it supports
  the local figure and does not replace it.
- **The raw `sort -u` over `cargo tree` lines** reads 366, 377 and 369, because `(*)` and
  `(proc-macro)` suffixes make one package two lines. The ratios do not change.

### What the measurement says about §4 and §5

- **The trade is packages and size against glue.** `aws-lc-rs` adds fewer packages (2 against
  7) and about 2.0 MB of binary against 0.1 MB for a lower bound of the other route.
- **The CMake objection to §5 is gone.** What remains against `aws-lc-rs` is a second C
  crypto library beside `ring` and the size above.
- **`aws-lc-rs` needs no glue.** With `prefer-post-quantum`, `provider()` offers
  `X25519MLKEM768`, `X25519`, `secp256r1`, `secp384r1` in that order; `outbound.rs`'s group test
  was changed to say so and passes. §4's open question about whether rustls's traits carry a
  third-party hybrid is therefore not on this route's path.
- **Not measured.** No handshake was made against a live endpoint, so §3's table is as it was.
  Windows is not on the matrix and was not tried. `deny.toml` and `tests/gates/feature_split.rs` were not edited on the
  scratch branch; §5 lists them for the route's real adoption.

The scratch branches carry no decision and can be deleted once this amendment merges.

## Amendment, 2026-12-21: §4 built (#2213)

### The traits carry a third-party hybrid

rustls 0.23.46 was read before any glue was written. `SupportedKxGroup` and `ActiveKeyExchange`
carry everything §4 needs:

- `SupportedKxGroup::start` returns the client's share, and `start_and_complete` lets a KEM
  answer a share whose reply depends on it, which is the server's side of ML-KEM.
- `ActiveKeyExchange::hybrid_component` names the classical half and its share. rustls's client
  (`client/hs.rs`) then sends that share a second time as its own `X25519` entry, provided the
  provider also offers `X25519` and the hybrid is offered first.
- When the server picks that entry, rustls calls `complete_hybrid_component` (`client/tls13.rs`).
  One X25519 key pair serves both offers, and a classical-only server costs no
  `HelloRetryRequest`.
- `usable_for_version` keeps the group off TLS 1.2.

rustls's own `aws_lc_rs::pq::hybrid` is built on the same public traits, so nothing in it is
private to rustls. §5 was not needed.

### What was built

`yidam/cli/src/outbound/hybrid.rs` is the group, and `outbound.rs::provider()` prepends it to
`ring`'s three. The offered groups are `X25519MLKEM768`, `X25519`, `secp256r1`, `secp384r1`.
ML-KEM-768 is `ml-kem` 0.3.7, pinned exactly, with `zeroize` and `hazmat` and without `alloc` or
`getrandom`. X25519 is rustls's `ring` group, used whole, and the randomness is `ring`'s
`SystemRandom`. The default build gains the seven packages the amendment above counted, and
`zeroize`, which was already in the graph.

### RFC 10024 publishes no test vectors

§4 asked for the glue to be held "to the RFC 10024 test vectors". RFC 10024 has none: no
appendix, no hex values, and no pointer to a vector file. The glue is held instead to:

- the layouts of its §4.1, §4.2 and §4.3, checked byte for byte against a server built from
  `ml-kem` and `ring::agreement` directly rather than from the module under test;
- the refusals its §4.2 asks for: a share of the wrong length, an encapsulation key that fails
  FIPS 203 §7.2's modulus check, and an all-zero X25519 secret;
- in-memory handshakes against local rustls servers with the hybrid, with only `ring`'s groups,
  with only P-256 (one `HelloRetryRequest`) and with TLS 1.2 only;
- an `#[ignore]`d test against live endpoints. Run on 2026-12-21, it negotiated
  `X25519MLKEM768` with `s3.us-east-1.amazonaws.com`, `sts.amazonaws.com` and
  `s3vectors.us-east-1.api.aws`, and `X25519` with `api.github.com`. An independent
  implementation agreeing on the secret is what settles the encoding and the combiner.

The ML-KEM primitive itself is `ml-kem`'s to test against FIPS 203's vectors, and it does.

## Amendment, 2026-12-21: the fallback is reported, as `ok` (#2215)

§7 left open whether `doctor` reports a classical fallback. It does: `yidam doctor --remote`
answers a new question, `vault-kx`, naming the group each `s3://` vault's connection
negotiated (`X25519MLKEM768`, or `X25519`, `secp256r1`, `secp384r1`).

- **Severity: `ok`, always.** §7 says "a fact and not a verdict". A `warn` would make
  `--strict` fail a repository over a store whose operator it does not control and cannot ask
  to change from here, and would read as a defect in a normal, working setup. RFC-0023's rule
  that unknown is not proof of protected is met by the line existing, so an operator can tell
  "hybrid" from "classical" from "not looked": the last is `skip`. Whether an operator treats a
  classical line as a finding is theirs to decide.
- **Opt-in, `--remote`.** `doctor` is documented as doing no network, and a handshake is a
  connection. Without `--remote` the check is `skip`, so the default run is as offline as before.
  The handshake sends nothing after it and uses no credentials.
- **Rows that are not a group.** A TLS 1.2 server always reads classical, since the hybrid is
  TLS 1.3's, and the row says so. A plain `http://` endpoint has no key exchange and is not
  connected to. A store that does not answer, or whose certificate does not verify, is a row
  that says why, and not a failure: reachability is `vault status --remote`'s.
- **How.** reqwest does not expose the rustls connection, so `outbound::negotiated_group` makes
  its own handshake with the same `ClientConfig` every client uses and reads
  `negotiated_key_exchange_group()`. Only the vault's S3 endpoint is asked; STS and S3 Vectors
  negotiated the hybrid when measured (§ above) and are not per-vault.
