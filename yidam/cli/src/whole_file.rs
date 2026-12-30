//! Writing a file whole: it holds its old text or all of the new one, never part of either.
//!
//! Below the command layer, because `crate::vault` writes `.yidam/index.lock` this way too (#3282).

use std::io;
use std::path::{Path, PathBuf};

/// A text written in full beside the file it will become.
pub(crate) struct Staged {
    pub(crate) temp: PathBuf,
    pub(crate) to: PathBuf,
}

impl Staged {
    pub(crate) fn place(&self) -> io::Result<()> {
        std::fs::rename(&self.temp, &self.to)
    }

    pub(crate) fn discard(&self) {
        let _ = std::fs::remove_file(&self.temp);
    }
}

/// Write `text` in full beside `path`, ready to be renamed over it.
pub(crate) fn stage(path: &Path, text: &str) -> io::Result<Staged> {
    use io::Write;
    // A rename would replace a symlink rather than write through it.
    let to = match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() => std::fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    // Not `.yml` at the end: nothing that walks a corpus may read a half-written one.
    let staged = Staged {
        temp: to.with_file_name(format!(".{name}.migrating")),
        to,
    };
    let write = || -> io::Result<()> {
        let mut f = std::fs::File::create(&staged.temp)?;
        f.write_all(text.as_bytes())?;
        if let Ok(m) = std::fs::metadata(&staged.to) {
            f.set_permissions(m.permissions())?;
        }
        f.sync_all()
    };
    match write() {
        Ok(()) => Ok(staged),
        Err(e) => {
            staged.discard();
            Err(e)
        }
    }
}

/// Write one file whole: it holds its old text or all of the new one, never part of either.
pub(crate) fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let staged = stage(path, text)?;
    staged.place().inspect_err(|_| staged.discard())
}
