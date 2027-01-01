//! Reading what git prints about paths and objects.
//!
//! [`Git::nul_fields`](super::Git::nul_fields) asks with `-z`, so a path arrives as it is. What
//! is here takes the fields apart. The parsers are pure: text in, records out.

/// One entry of a `--raw` listing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RawChange {
    /// The status letter, without the score a rename or a copy carries.
    pub status: u8,
    /// Whether each side is a regular file (including executable files).
    pub regular_before: bool,
    pub regular_after: bool,
    /// The blob before, all zeroes for an addition.
    pub src: String,
    /// The blob after, all zeroes for a deletion.
    pub dst: String,
    /// The path after, or the only one.
    pub path: String,
    /// The path a rename or a copy started from.
    pub was: Option<String>,
}

impl RawChange {
    /// The path before, which differs from `path` only under a rename or a copy.
    pub fn before(&self) -> &str {
        self.was.as_deref().unwrap_or(&self.path)
    }
}

/// A `--raw -z` listing from `log` or `diff-tree --stdin`: each header, with the changes under it.
///
/// git ends a header with a NUL as it ends a path, and `log` starts the first entry under one
/// with a newline. An entry is `:<mode> <mode> <src> <dst> <status>`, then one path, or two for
/// a rename and a copy. A path is taken by its place, so none can be read as a header.
pub(crate) fn raw_changes(fields: Vec<String>) -> Vec<(String, Vec<RawChange>)> {
    let mut out: Vec<(String, Vec<RawChange>)> = Vec::new();
    let mut fields = fields.into_iter();
    while let Some(field) = fields.next() {
        let entry = field.strip_prefix('\n').unwrap_or(&field);
        let Some(meta) = entry.strip_prefix(':') else {
            out.push((entry.to_string(), Vec::new()));
            continue;
        };
        let meta: Vec<&str> = meta.split(' ').collect();
        let [before, after, src, dst, status] = meta[..] else {
            continue;
        };
        let status = status.as_bytes().first().copied().unwrap_or_default();
        let Some(first) = fields.next() else { break };
        let (path, was) = match status {
            b'R' | b'C' => match fields.next() {
                Some(second) => (second, Some(first)),
                None => break,
            },
            _ => (first, None),
        };
        if let Some((_, changes)) = out.last_mut() {
            changes.push(RawChange {
                status,
                regular_before: before.starts_with("100"),
                regular_after: after.starts_with("100"),
                src: src.to_string(),
                dst: dst.to_string(),
                path,
                was,
            });
        }
    }
    out
}

/// A `log --name-only -z` listing: the `N` fields of each header, with the paths under it.
///
/// The caller's `--format` starts with `%x00` and puts a `%x00` between fields, the first of which
/// is never empty. No path is empty either, so an empty field is where a record starts, and the
/// fields after it are taken by their place. Any other mark could be a byte of a path: `-z` hands
/// on a `0x1e` that git would otherwise have escaped.
pub(crate) fn named_changes<const N: usize>(
    fields: Vec<String>,
) -> Vec<([String; N], Vec<String>)> {
    let mut out: Vec<([String; N], Vec<String>)> = Vec::new();
    let mut fields = fields.into_iter();
    while let Some(field) = fields.next() {
        if field.is_empty() {
            let header: Vec<String> = fields
                .by_ref()
                .skip_while(String::is_empty)
                .take(N)
                .collect();
            let Ok(header) = header.try_into() else { break };
            out.push((header, Vec::new()));
        } else if let Some((_, paths)) = out.last_mut() {
            // The newline is git's, before the first path only.
            let path = match paths.is_empty() {
                true => field.strip_prefix('\n').unwrap_or(&field),
                false => &field,
            };
            paths.push(path.to_string());
        }
    }
    out
}

/// The `<object> <type> <size>` line `cat-file --batch` and `--batch-check` answer with, or
/// `None` where git did not find the object.
///
/// For one it did not find, git repeats the name it was asked for and adds a word: `missing` or
/// `ambiguous`. The name may hold spaces, so `HEAD:Q3 report 2026 v2/absent missing` has a
/// number for its third word. A found object's line is three words and the last is a number. In
/// the other answer the last word never is one (#2915).
pub(crate) fn object_header(line: &str) -> Option<(&str, &str, usize)> {
    let mut words = line.trim_end_matches('\n').split(' ');
    let (oid, kind, size) = (words.next()?, words.next()?, words.next()?);
    if words.next().is_some() {
        return None;
    }
    Some((oid, kind, size.parse().ok()?))
}

/// The path in a patch's `--- ` or `+++ ` line, which `-z` does not change.
///
/// git writes a name that holds a `"`, a backslash or a control character as a C string, and
/// puts a tab after one that holds a space.
pub(crate) fn patch_path(written: &str) -> String {
    let Some(quoted) = written
        .strip_prefix('"')
        .and_then(|w| w.trim_end_matches('\t').strip_suffix('"'))
    else {
        return written.strip_suffix('\t').unwrap_or(written).to_string();
    };
    let mut out = Vec::new();
    let mut bytes = quoted.bytes();
    while let Some(b) = bytes.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        match bytes.next() {
            Some(b'a') => out.push(7),
            Some(b'b') => out.push(8),
            Some(b't') => out.push(b'\t'),
            Some(b'n') => out.push(b'\n'),
            Some(b'v') => out.push(11),
            Some(b'f') => out.push(12),
            Some(b'r') => out.push(b'\r'),
            // Three octal digits, for any other byte.
            Some(high @ b'0'..=b'3') => {
                let low = [bytes.next(), bytes.next()];
                let digits = low.into_iter().flatten().map(|d| d.wrapping_sub(b'0') & 7);
                out.push(digits.fold(high - b'0', |byte, d| (byte << 3) | d));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As git 2.50.1 printed them, with `^@` for a NUL.
    fn fields(printed: &str) -> Vec<String> {
        let mut fields: Vec<String> = printed.split("^@").map(str::to_string).collect();
        assert_eq!(fields.pop().as_deref(), Some(""));
        fields
    }

    #[test]
    fn a_raw_listing_gives_each_header_its_changes() {
        let got = raw_changes(fields(
            "C one 5^@\n:000000 100644 0 a A^@s/b.yml^@:100644 100644 b b R100^@s/q\"u.yml^@C \
             x.yml^@C two 6^@C three 7^@\n:100644 000000 c 0 D^@ s\\y ^@",
        ));
        let heads: Vec<&str> = got.iter().map(|(h, _)| h.as_str()).collect();
        assert_eq!(heads, ["C one 5", "C two 6", "C three 7"]);
        assert_eq!(got[0].1[0].path, "s/b.yml");
        assert!(!got[0].1[0].regular_before && got[0].1[0].regular_after);
        assert!(got[2].1[0].regular_before && !got[2].1[0].regular_after);
        assert_eq!((got[0].1[0].src.as_str(), got[0].1[0].status), ("0", b'A'));
        // A path that reads like a header is still the rename's second path.
        assert_eq!(got[0].1[1].path, "C x.yml");
        assert_eq!(got[0].1[1].was.as_deref(), Some("s/q\"u.yml"));
        assert_eq!(got[0].1[1].status, b'R');
        assert!(got[1].1.is_empty());
        assert_eq!(got[2].1[0].path, " s\\y ");
    }

    #[test]
    fn a_name_only_listing_gives_each_header_its_paths() {
        // An empty second field, no paths, and paths that hold the bytes a format might mark with.
        let got = named_changes(fields(
            "^@one^@^@\na b.md^@\u{1e}c\\d.md^@e\u{1f}f^@^@two^@x^@^@three^@^@\n\u{1e}g^@",
        ));
        let header = |a: &str, b: &str| [a.to_string(), b.to_string()];
        let paths = |paths: &[&str]| paths.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        assert_eq!(
            got,
            [
                (
                    header("one", ""),
                    paths(&["a b.md", "\u{1e}c\\d.md", "e\u{1f}f"])
                ),
                (header("two", "x"), vec![]),
                (header("three", ""), paths(&["\u{1e}g"])),
            ]
        );
    }

    #[test]
    fn an_absent_object_is_absent_whatever_its_name_holds() {
        assert_eq!(object_header("abc blob 12\n"), Some(("abc", "blob", 12)));
        for absent in [
            "HEAD:Q3 report 2026 v2/absent missing",
            "HEAD:x blob 7/absent missing",
            "HEAD:x blob missing",
            "HEAD:absent missing",
            "ab1 ambiguous",
            "",
        ] {
            assert_eq!(object_header(absent), None, "{absent}");
        }
    }

    #[test]
    fn a_patch_header_is_read_back_to_the_name() {
        for (written, path) in [
            ("b/src/lib.rs", "b/src/lib.rs"),
            ("b/my src/lib.rs\t", "b/my src/lib.rs"),
            (r#""b/q\"u\\o\te.rs""#, "b/q\"u\\o\te.rs"),
            (r#""b/a \"b\".rs"	"#, "b/a \"b\".rs"),
            (r#""b/\303\251\001.rs""#, "b/é\u{1}.rs"),
            ("/dev/null", "/dev/null"),
        ] {
            assert_eq!(patch_path(written), path, "{written}");
        }
    }
}
