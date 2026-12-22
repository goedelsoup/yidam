//! The secret that keeps a committed question from being guessed (#2552).
//!
//! A line's `args_digest` is a plain SHA-256 of a call's arguments, and arguments are often
//! guessable: a surname, a class, a property value. Committed as it stands, it lets anyone with
//! the repository hash a guess and look for it. So a fold commits an HMAC-SHA-256 of the digest
//! instead, under a secret that never leaves the working tree it was made in.
//!
//! # The input is the digest, not the arguments
//!
//! An older fold committed plain digests and nothing keeps the arguments behind them. Keying the
//! digest itself means those entries can be converted where they stand, and the same question
//! gets the same id whether it was converted or folded fresh.
//!
//! # What the secret is not
//!
//! It is not recoverable and not shared. Without it a repeat question gets a new id, and two
//! working trees give one question two ids unless the file is copied between them. So a secret
//! that cannot be read is an error, and is never replaced: a new one would break every count's
//! continuity without saying so.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// The secret's file, relative to the corpus root. Beside the record, under the same ignore rule.
pub(crate) const SECRET: &str = ".yidam/record/question.key";

/// What a keyed id begins with, so that it cannot be taken for a plain `sha256:` digest.
pub(crate) const KEYED: &str = "hmac-sha256:";

const BYTES: usize = 32;

/// The secret. No `Debug`, no `Serialize` and no accessor: nothing can print it by accident.
pub(crate) struct Key([u8; BYTES]);

/// Whether `id` is already keyed, under this secret or another working tree's.
pub(crate) fn is_keyed(id: &str) -> bool {
    id.strip_prefix(KEYED)
        .is_some_and(|hex| hex.len() == BYTES * 2 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

impl Key {
    /// A secret a test can name, with no file behind it.
    #[cfg(test)]
    pub fn fixed(byte: u8) -> Self {
        Self([byte; BYTES])
    }

    /// `digest` as a committed id. One that is keyed already is returned as it is: it may be
    /// another working tree's, and keying it again would make one question into two.
    pub fn id(&self, digest: &str) -> String {
        if is_keyed(digest) {
            return digest.to_string();
        }
        // HMAC pads a short key with zeros to its hash's block, so this is the 32-byte key.
        let mut block = [0u8; 64];
        block[..BYTES].copy_from_slice(&self.0);
        let mut mac = <Hmac<Sha256> as KeyInit>::new(&block.into());
        mac.update(digest.as_bytes());
        format!("{KEYED}{}", hex::encode(mac.finalize().into_bytes()))
    }

    /// The secret in `root`, or `None` where there is none. Never creates one, so a command that
    /// only reads can call it in any clone.
    pub fn load(root: &Path) -> Result<Option<Self>> {
        let path = root.join(SECRET);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => bail!("reading {} ({e})\n  {KEEP}", path.display()),
        };
        // The content is not quoted: a damaged secret is still most of a secret.
        let text = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
        let mut key = [0; BYTES];
        if hex::decode_to_slice(text, &mut key).is_err() {
            bail!(
                "{} is not a question secret: it should hold {} hexadecimal digits.\n  {KEEP}",
                path.display(),
                BYTES * 2
            );
        }
        Ok(Some(Self(key)))
    }

    /// The secret in `root`, made now if there is none. Refuses unless git ignores the file.
    pub fn load_or_create(root: &Path) -> Result<Self> {
        let path = root.join(SECRET);
        crate::cmd::serve::record::refuse_unless_ignored(
            root,
            Path::new(SECRET),
            Path::new(SECRET),
            "it holds the secret that keeps committed question digests from being guessed.\n  \
             Add `.yidam/record/` to `.gitignore`, and if the file is tracked already, \
             `git rm --cached` it.",
        )?;
        if let Some(key) = Self::load(root)? {
            return Ok(key);
        }
        create(&path).with_context(|| format!("creating {}", path.display()))?;
        // Read back rather than kept: another fold may have made it first, and its is the one
        // both must use.
        match Self::load(root)? {
            Some(key) => Ok(key),
            None => bail!("{} was removed as it was created", path.display()),
        }
    }
}

const KEEP: &str = "Restore it from a copy if there is one. Nothing replaces it, because under a \
                    new secret every question already counted gets a new id.\n  To accept that, \
                    delete the file and fold again.";

/// Put a new secret at `path`, or leave the one that is there.
///
/// Written whole to a file of its own and then linked into place. A link fails where the name
/// exists, so of two folds exactly one wins, and neither can read the other's half-written.
fn create(path: &Path) -> Result<()> {
    let dir = path.parent().context("the secret has no directory")?;
    std::fs::create_dir_all(dir)?;
    let mut key = [0u8; BYTES];
    let mut name = [0u8; 8];
    for buf in [&mut key[..], &mut name[..]] {
        getrandom::fill(buf)
            .map_err(|e| anyhow::anyhow!("the system gave no random bytes ({e})"))?;
    }
    let draft: PathBuf = dir.join(format!(".question.key.{}", hex::encode(name)));
    let linked = write_private(&draft, &key).and_then(|()| std::fs::hard_link(&draft, path));
    let removed = std::fs::remove_file(&draft);
    match linked {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.into()),
        _ => removed?,
    }
    // The commit this secret is for survives a power cut, so the secret's name has to as well.
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

/// Write `key` to a new file only its owner can read, where the platform has such a thing.
fn write_private(path: &Path, key: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(format!("{}\n", hex::encode(key)).as_bytes())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        crate::git::Git::new(dir.path())
            .args(["init", "-q"])
            .output()
            .unwrap();
        std::fs::write(dir.path().join(".gitignore"), ".yidam/record/\n").unwrap();
        dir
    }

    fn write(root: &Path, text: &str) {
        std::fs::create_dir_all(root.join(".yidam/record")).unwrap();
        std::fs::write(root.join(SECRET), text).unwrap();
    }

    /// Against another implementation. The expected value is
    /// `printf %s sha256:ab | openssl dgst -sha256 -mac HMAC -macopt hexkey:0101…`.
    #[test]
    fn an_id_is_the_hmac_of_the_plain_digest() {
        let id = Key([1; BYTES]).id("sha256:ab");
        assert_eq!(
            id,
            "hmac-sha256:4f339f148e96839b3f727909ba72b78b848213f72c821f1102b6ec312dae7914"
        );
        assert!(is_keyed(&id));
    }

    #[test]
    fn an_id_already_keyed_is_not_keyed_again() {
        let theirs = Key([1; BYTES]).id("sha256:ab");
        assert_eq!(Key([2; BYTES]).id(&theirs), theirs);
        assert!(!is_keyed("hmac-sha256:short"));
        assert!(!is_keyed(&format!("sha256:{}", "a".repeat(64))));
    }

    #[test]
    fn reading_never_makes_a_secret() {
        let dir = repo();
        assert!(Key::load(dir.path()).unwrap().is_none());
        assert!(!dir.path().join(".yidam").exists());
    }

    #[test]
    fn folds_racing_for_a_secret_all_get_one() {
        let dir = repo();
        let ids: std::collections::BTreeSet<String> = std::thread::scope(|s| {
            let each: Vec<_> = (0..8)
                .map(|_| s.spawn(|| Key::load_or_create(dir.path()).unwrap().id("q")))
                .collect();
            each.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert_eq!(ids.len(), 1);
        let left: Vec<_> = std::fs::read_dir(dir.path().join(".yidam/record"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["question.key"], "a draft of the secret was left");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = repo();
        Key::load_or_create(dir.path()).unwrap();
        let mode = std::fs::metadata(dir.path().join(SECRET)).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_damaged_secret_is_refused_unquoted_and_left_alone() {
        for damaged in ["", "c0ffee", &"z".repeat(64), &"ab".repeat(33)] {
            let dir = repo();
            write(dir.path(), damaged);
            for said in [
                Key::load(dir.path()).err().unwrap(),
                Key::load_or_create(dir.path()).err().unwrap(),
            ] {
                let said = format!("{said:#}");
                assert!(said.contains("is not a question secret"), "{said}");
                assert!(damaged.is_empty() || !said.contains(damaged), "{said}");
            }
            let after = std::fs::read_to_string(dir.path().join(SECRET)).unwrap();
            assert_eq!(after, damaged);
        }
    }

    #[test]
    fn a_secret_git_would_commit_is_never_made() {
        let dir = repo();
        std::fs::write(dir.path().join(".gitignore"), "").unwrap();
        let said = format!("{:#}", Key::load_or_create(dir.path()).err().unwrap());
        assert!(said.contains("is not ignored by git"), "{said}");
        assert!(!dir.path().join(SECRET).exists());
    }
}
