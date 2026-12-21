//! Web identity against an STS emulator, with the lease it issues signing S3 requests (#2235).
//!
//! # Why this is `#[ignore]`d
//!
//! CI is hermetic. These tests need a moto server in a container, so they do not run by
//! default and do not run on a pull request. They are committed for the same reason
//! `vault_s3.rs` is: they are the first place an STS this repository did not write answers
//! `vault/web_identity.rs`, which is otherwise tested against a `TcpListener` answered by hand.
//!
//! # What they settle, and what they do not
//!
//! moto implements `AssumeRoleWithWebIdentity`, and with its IAM checks on it verifies the
//! signature, and the session token, of every S3 request made with the keys it issued. So a
//! round trip here settles three claims:
//!
//! 1. **The form body is one a third-party STS reads.** `request_body` names the action,
//!    version, role and token in the shape moto parses.
//! 2. **The parser reads a response it did not write.** moto's `<Expiration>` carries
//!    microseconds, which the hand-written fixture in `web_identity.rs` does not.
//! 3. **The lease signs.** The access key, secret and session token come back from STS and go
//!    out on the S3 request: a missing or wrong `x-amz-security-token` and moto answers 403.
//!    No static key is given to the binary at all, so nothing else could have signed.
//!
//! They do **not** settle what #2106 asks of a real STS. moto accepts any token, so the
//! token's signature, its issuer and the role's trust policy go unchecked. Its error codes are
//! its own, so the transient-error list is not exercised. And AWS's `<Expiration>` format is
//! AWS's, not moto's. #2106 stays open for that run.
//!
//! # The run
//!
//! 2026-12-05, `motoserver/moto:5.2.6` on a local Docker, region `us-east-1`. The unmutated
//! test passed in about 2s. Each line below broke the code and the test failed:
//!
//! | Mutation | Claim | Failed with |
//! |---|---|---|
//! | `x-amz-security-token` left out of the signed headers (`sigv4.rs`) | 3 | S3 403 |
//! | `<SessionToken>` dropped from the lease | 3 | S3 403 |
//! | the lease's secret read from `<AccessKeyId>` | 3 | S3 403 |
//! | `Action=` misspelled in the form | 1 | STS 500 |
//! | the token sent unescaped | 1 | STS 500 |
//! | fractional seconds no longer stripped from `<Expiration>` | 2 | "not a UTC timestamp" |
//!
//! The unescaped token is caught for moto's reasons, not ours: a raw `/` in the body makes
//! moto route the form to no service. moto never reads the token's value, so a token that
//! arrived altered but well-formed would pass here.
//!
//! # One free action
//!
//! moto's IAM checks cannot answer an unsigned request: they fail with a 500 where AWS would
//! accept `AssumeRoleWithWebIdentity` unsigned. moto counts actions, and lets the first
//! `INITIAL_NO_AUTH_ACTION_COUNT` through unchecked, a count `/moto-api/reset-auth` sets at
//! runtime. So each binary run that talks to the bucket is preceded by a reset to one: the
//! exchange is that one, and every S3 request after it is checked. [`auth_is_enforced`] asserts
//! the checks are on before each run, so a green result cannot come from an open emulator.
//!
//! # Running them
//!
//! ```sh
//! docker run -d --rm --name yidam-moto -p 4599:5000 motoserver/moto:5.2.6
//!
//! YIDAM_TEST_STS_EMULATOR=1 \
//!   cargo test --test suite vault_web_identity:: -- --ignored --test-threads=1
//! ```
//!
//! Port 4599, not moto's 5000: macOS answers 5000 itself, for AirPlay, with a 403.
//! `--test-threads=1` is not optional: moto's action count is one counter for the server.
//!
//! Without `YIDAM_TEST_STS_EMULATOR` they skip. **That skip reads as success**: an unarmed run
//! prints `ok` in 0.00s, and the notice shows only under `--nocapture`. An armed run takes a
//! second or two.

use std::path::Path;
use std::process::Command;

use crate::common;

const ENDPOINT: &str = "http://127.0.0.1:4599";
const BUCKET: &str = "yidam-web-identity-test";
const ROLE: &str = "yidam-vault";
const ROLE_ARN: &str = "arn:aws:iam::123456789012:role/yidam-vault";

fn enabled() -> bool {
    if !common::flag(
        "YIDAM_TEST_STS_EMULATOR",
        std::env::var("YIDAM_TEST_STS_EMULATOR").ok(),
    ) {
        ci_report::skipped(&format!(
            "set YIDAM_TEST_STS_EMULATOR=1 and run a moto server on {ENDPOINT}"
        ));
        return false;
    }
    true
}

/// `curl` with `args`, returning the HTTP status and the body.
fn curl(args: &[&str]) -> (String, String) {
    let out = Command::new("curl")
        .args(["-s", "--max-time", "10", "-w", "\n%{http_code}"])
        .args(args)
        .output()
        .expect("curl");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", &text));
    (code.trim().to_string(), body.to_string())
}

/// Set how many actions moto lets through before it checks signatures. `inf` turns the checks
/// off; a number resets the count and lets that many through.
fn reset_auth(count: &str) {
    let (code, body) = curl(&[
        "-X",
        "POST",
        "-H",
        "content-type: text/plain",
        "--data-binary",
        count,
        &format!("{ENDPOINT}/moto-api/reset-auth"),
    ]);
    assert_eq!(code, "200", "moto's reset-auth answered {code}: {body}");
}

/// One signed IAM call, made while the checks are off. moto routes an IAM form by the scope
/// of its signature, so it is signed, with keys nothing checks.
fn iam(form: &str) {
    let (code, body) = curl(&[
        "-X",
        "POST",
        "--aws-sigv4",
        "aws:amz:us-east-1:iam",
        "-u",
        "setup:setup",
        "-H",
        "content-type: application/x-www-form-urlencoded",
        "--data",
        form,
        &format!("{ENDPOINT}/"),
    ]);
    assert!(
        code == "200" || body.contains("EntityAlreadyExists"),
        "IAM answered {code}: {body}"
    );
}

/// The role the pod assumes, allowed S3 and nothing else, and the bucket it writes to. moto
/// collects the role's policies when it checks a request signed with the role's lease, so
/// without the policy every S3 request is denied, and without the role it errors.
fn ensure_role_and_bucket() {
    reset_auth("inf");
    let enc = |s: &str| {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    let trust = r#"{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Principal":{"Federated":"arn:aws:iam::123456789012:oidc-provider/yidam.test"},"Action":"sts:AssumeRoleWithWebIdentity"}]}"#;
    let policy = r#"{"Version":"2012-10-17","Statement":[{"Effect":"Allow","Action":"s3:*","Resource":"*"}]}"#;
    iam(&format!(
        "Action=CreateRole&Version=2010-05-08&RoleName={ROLE}&AssumeRolePolicyDocument={}",
        enc(trust)
    ));
    iam(&format!(
        "Action=PutRolePolicy&Version=2010-05-08&RoleName={ROLE}&PolicyName=s3&PolicyDocument={}",
        enc(policy)
    ));
    let (code, body) = curl(&[
        "-X",
        "PUT",
        "--aws-sigv4",
        "aws:amz:us-east-1:s3",
        "-u",
        "setup:setup",
        &format!("{ENDPOINT}/{BUCKET}"),
    ]);
    assert!(
        code == "200" || code == "409",
        "creating the bucket returned {code}: {body}"
    );
}

/// Turn moto's checks on and show they are on: a request signed with a key moto never issued
/// is turned away. Then reset the count to one, which the binary's exchange will spend.
///
/// Without the first half, a moto started with its checks off would pass every test here
/// while checking nothing, the session token included.
fn auth_is_enforced() {
    reset_auth("0");
    let (code, body) = curl(&[
        "--aws-sigv4",
        "aws:amz:us-east-1:s3",
        "-u",
        "AKIANEVERISSUED:nothing",
        &format!("{ENDPOINT}/{BUCKET}"),
    ]);
    assert_eq!(
        code, "403",
        "moto served a request signed with a key it never issued, so its checks are off \
         and nothing below would be checked: {body}"
    );
    reset_auth("1");
}

/// A derived repository whose `default` vault is the bucket, with no keys anywhere: only the
/// role and the token file the platform would project.
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    common::git::git(tmp.path(), &["init", "-q"]);
    std::fs::create_dir_all(tmp.path().join(".yidam/catalog")).unwrap();
    std::fs::write(
        tmp.path().join(".yidam/config.toml"),
        format!(
            "[vault.default]\nurl = \"s3://{BUCKET}/corpus\"\nendpoint = \"{ENDPOINT}\"\n\
             region = \"us-east-1\"\naudience = \"the test suite\"\n"
        ),
    )
    .unwrap();
    // Any string: moto does not check the token. A JWT's shape, so the form escapes what a
    // real one would carry.
    std::fs::write(
        tmp.path().join("token"),
        "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiJ5aWRhbSJ9.c2lnbmF0dXJl+/=\n",
    )
    .unwrap();
    tmp
}

fn run(dir: &Path, cache: &Path, args: &[&str]) -> common::Run {
    common::Run::of(
        common::yidam()
            .current_dir(dir)
            .env("YIDAM_CACHE_DIR", cache)
            .env("AWS_ROLE_ARN", ROLE_ARN)
            .env("AWS_WEB_IDENTITY_TOKEN_FILE", dir.join("token"))
            .env("AWS_ENDPOINT_URL_STS", ENDPOINT)
            .args(args),
    )
}

/// **The lease signs.** An artifact goes up and comes back down with credentials that exist
/// only because STS issued them, on requests moto checks for the lease's signature and token.
#[test]
#[ignore = "needs a moto server; see the module header"]
fn a_lease_from_sts_round_trips_an_artifact_through_s3() {
    if !enabled() {
        return;
    }
    ensure_role_and_bucket();

    let tmp = repo();
    let cache = tmp.path().join("cache");
    let body: &[u8] = b"bytes that only a role's lease may write";
    let src = tmp.path().join("paper.pdf");
    std::fs::write(&src, body).unwrap();

    // Into the local cache. No S3, so no exchange.
    let put = run(tmp.path(), &cache, &["vault", "put", src.to_str().unwrap()]);
    assert!(put.success(), "{}", put.said());
    let digest = put.stdout.trim().to_string();
    std::fs::write(
        tmp.path().join(".yidam/catalog/paper.md"),
        format!(
            "---\nname: Paper\ndescription: A test document.\ntype: paper\n\
             artifacts:\n  - sha256: {digest}\n    redistributable: true\n---\n\nBody.\n"
        ),
    )
    .unwrap();

    auth_is_enforced();
    let push = run(
        tmp.path(),
        &cache,
        &["vault", "push", "--artifact", &digest],
    );
    assert!(
        push.success(),
        "push with the lease was turned away:\n{}",
        push.said()
    );

    auth_is_enforced();
    let fresh = tmp.path().join("fresh-cache");
    let get = run(tmp.path(), &fresh, &["vault", "get", &digest]);
    assert!(
        get.success(),
        "get with the lease was turned away:\n{}",
        get.said()
    );
    assert_eq!(
        std::fs::read(get.stdout.trim()).unwrap(),
        body,
        "the bytes that came back are not the bytes that went up"
    );
}
