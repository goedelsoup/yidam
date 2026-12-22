//! What a bundle's archive may hold before any of it is unpacked.
//!
//! A `.yiz` from another corpus is another party's bytes, and gzip and tar both let a few of
//! them claim a great many. [`check`] reads the archive once, holding none of it, and refuses
//! one no `yidam bundle` writes. Everything that unpacks a dependency calls it first, so the
//! second read is of an archive whose size and shape are known.
//!
//! The scan is of the *raw* entries. The `tar` crate reads a long name or a pax header into
//! memory whole before it hands over the entry that header describes, so a limit applied to
//! the entries it yields is applied too late.
//!
//! A corpus's own index (`vault/derived.rs`) is not checked here: its author is the person
//! running yidam, and a vector index has no size worth guessing.

use std::io::{Cursor, Read};

use anyhow::{bail, Context, Result};

/// The most a bundle may unpack to, headers and padding included: 1 GiB.
pub(crate) const MAX_UNPACKED: u64 = 1 << 30;

/// The most entries a bundle may hold. Each costs a file, whatever its size.
const MAX_ENTRIES: usize = 100_000;

/// The most one long-name or pax header may hold. A path is a few hundred bytes.
const MAX_EXTENSION: u64 = 64 << 10;

/// The most `manifest.yml` may hold, which is read into memory and parsed.
pub(crate) const MAX_MANIFEST: u64 = 16 << 20;

/// Refuse an archive that would unpack past what a bundle holds.
pub(crate) fn check(archive: &[u8]) -> Result<()> {
    check_within(archive, MAX_UNPACKED)
}

fn check_within(archive: &[u8], max: u64) -> Result<()> {
    let gz = flate2::read::GzDecoder::new(Cursor::new(archive));
    let mut tar = tar::Archive::new(Limited {
        inner: gz,
        max,
        read: 0,
    });
    for (n, entry) in tar.entries()?.raw(true).enumerate() {
        let mut entry = entry.context("reading the bundle")?;
        if n >= MAX_ENTRIES {
            bail!("the bundle holds more than {MAX_ENTRIES} entries");
        }
        let kind = entry.header().entry_type();
        // A sparse entry's size is whatever its header says, with no bytes sent for it.
        if kind.is_gnu_sparse() {
            bail!("the bundle has a sparse entry, which `yidam bundle` never writes");
        }
        let pax = kind.is_pax_local_extensions() || kind.is_pax_global_extensions();
        if !(pax || kind.is_gnu_longname() || kind.is_gnu_longlink()) {
            continue;
        }
        let size = entry.header().entry_size()?;
        if size > MAX_EXTENSION {
            bail!("the bundle has a {size}-byte header; the most allowed is {MAX_EXTENSION}");
        }
        // A pax `size` replaces the one in the header after it. This scan reads that header and
        // the unpacker reads the replacement, so the two would walk different entries.
        if pax {
            let mut text = Vec::new();
            entry.read_to_end(&mut text)?;
            if text.windows(6).any(|w| w == b" size=") {
                bail!("the bundle has a pax header that restates an entry's size");
            }
        }
    }
    Ok(())
}

/// A reader that fails past `max` bytes, so skipping over an entry is counted as reading it.
struct Limited<R> {
    inner: R,
    max: u64,
    read: u64,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        if self.read > self.max {
            return Err(std::io::Error::other(format!(
                "it unpacks to more than {} bytes, the most a bundle may",
                self.max
            )));
        }
        Ok(n)
    }
}

/// Archives [`check`] refuses, for its tests and its callers'.
#[cfg(test)]
pub(crate) mod hostile {
    use std::io::Write;

    fn header(kind: tar::EntryType, name: &str, size: u64) -> tar::Header {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(kind);
        h.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
        h.set_mode(0o644);
        h.set_size(size);
        h.set_cksum();
        h
    }

    /// Entries as raw header and body pairs, padded and gzipped.
    pub(crate) fn gz(entries: &[(tar::Header, Vec<u8>)]) -> Vec<u8> {
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        for (h, body) in entries {
            out.write_all(h.as_bytes()).unwrap();
            out.write_all(body).unwrap();
            out.write_all(&vec![0; body.len().next_multiple_of(512) - body.len()])
                .unwrap();
        }
        out.write_all(&[0; 1024]).unwrap();
        out.finish().unwrap()
    }

    pub(crate) fn file(name: &str, body: &[u8]) -> (tar::Header, Vec<u8>) {
        let h = header(tar::EntryType::Regular, name, body.len() as u64);
        (h, body.to_vec())
    }

    /// No bytes sent, and `claimed` bytes when read.
    pub(crate) fn sparse(claimed: u64) -> Vec<u8> {
        let mut h = header(tar::EntryType::GNUSparse, "corpus/a.yml", 0);
        let g = h.as_gnu_mut().unwrap();
        g.realsize = octal(claimed);
        g.sparse[0].offset = octal(claimed);
        g.sparse[0].numbytes = octal(0);
        h.set_cksum();
        gz(&[(h, vec![])])
    }

    fn octal(n: u64) -> [u8; 12] {
        let mut out = [0; 12];
        out[..11].copy_from_slice(format!("{n:011o}").as_bytes());
        out
    }

    pub(crate) fn long_name(len: usize) -> Vec<u8> {
        let h = header(tar::EntryType::GNULongName, "././@LongLink", len as u64);
        gz(&[(h, vec![b'a'; len]), file("corpus/a.yml", b"a")])
    }

    /// A pax `size` over a body holding a second archive's entries: what the scan steps over
    /// as one file, the unpacker would read as several.
    pub(crate) fn pax_size() -> Vec<u8> {
        let record = b"10 size=0\n".to_vec();
        let h = header(tar::EntryType::XHeader, "pax", record.len() as u64);
        gz(&[(h, record), file("corpus/a.yml", &[b'a'; 512])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(archive: &[u8], max: u64) -> String {
        format!("{:#}", check_within(archive, max).unwrap_err())
    }

    #[test]
    fn an_archive_is_held_to_what_it_unpacks_to() {
        let zeros = hostile::gz(&[hostile::file("corpus/a.yml", &vec![0; 1 << 20])]);
        assert!(zeros.len() < 10_000);
        assert!(check_within(&zeros, 2 << 20).is_ok());
        assert!(refused(&zeros, 1 << 20).contains("unpacks to more than"));
    }

    #[test]
    fn a_header_that_claims_what_was_not_sent_is_refused() {
        assert!(refused(&hostile::sparse(1 << 30), MAX_UNPACKED).contains("sparse"));
        assert!(refused(&hostile::long_name(1 << 20), MAX_UNPACKED).contains("-byte header"));
        assert!(refused(&hostile::pax_size(), MAX_UNPACKED).contains("restates"));
    }

    /// A path past tar's 100 bytes is written as a long name, and a deep corpus has them.
    #[test]
    fn an_ordinary_long_name_passes() {
        assert!(check(&hostile::long_name(300)).is_ok());
    }

    #[test]
    fn a_bundle_of_too_many_files_is_refused() {
        let many = vec![hostile::file("corpus/a.yml", b""); MAX_ENTRIES + 1];
        assert!(refused(&hostile::gz(&many), MAX_UNPACKED).contains("entries"));
    }
}
