//! A text reading of a PDF artifact — the bytes a quotation of one is compared with (#1172).
//!
//! # Stored, not computed
//!
//! A quotation is checked verbatim, and a check is only verbatim over bytes whose digest git
//! records. Text extracted on every lint would be the output of whichever extractor this
//! binary linked, and a crate bump would change a finding with nothing in the corpus having
//! changed. So a reading is extracted once, filed in the vault cache under its own digest like
//! any artifact, and recorded beside the PDF it was read from:
//!
//! ```yaml
//! artifacts:
//!   - sha256: 2a985bfe…
//!     media_type: application/pdf
//!     text:
//!       sha256: 91c3e0d4…
//!       extractor: pdf-extract 0.12.1
//! ```
//!
//! Lint then reads text, as it does for any text artifact, and needs no PDF code at all. The
//! extractor is named so a person can reproduce the reading; it is never re-run to check one.
//!
//! # Why nested and not a second record
//!
//! A second record in `artifacts:` would be a second revision to `quotations`, and every
//! quotation of a one-PDF entry would suddenly need a `sha256:` pin. It would also be one to
//! every binary that predates this, which would report those quotations unresolved. A reading
//! is not a revision of the document: the pin still names the PDF, and the reading follows it.
//!
//! # Which extractor, measured
//!
//! Against 300 PDFs from a vault cache, `pdf-extract` 0.12.1 and `lopdf` 0.45 both read all
//! 300 without an error, and both gave byte-identical output across two processes. Scored
//! against `pdftotext` — 8-word spans drawn from its output, over the 68 of 100 with a text
//! layer — `pdf-extract` held 78% and `lopdf` 48%. The misses are reading order in tables and
//! line-end hyphens, not glyph mapping: the two agree on every non-ASCII character counted.
//!
//! Three of those 68 read as empty. A reading with no letters in it is refused rather than
//! recorded ([`extract`]), because compared against, it would report every quotation as drift.
//!
//! # Line-end hyphens
//!
//! Extracted text keeps the hyphen a line broke at, so a reading says `Hardin- Madison` where
//! the page shows `Hardin-Madison` over a line break, and `veto- ing` where it shows `veto-ing`.
//! Which one was meant is not in the bytes. So at a hyphen that ends a line, [`Reading::holds`]
//! accepts a span with the hyphen, without it, or as extracted. Everywhere else a hyphen is
//! compared like any other character.

/// The extractor a reading written by this build names. Equal to the exact `pdf-extract` pin
/// in `Cargo.toml`, which `the_extractor_named_is_the_one_pinned` holds.
pub const EXTRACTOR: &str = "pdf-extract 0.12.1";

/// Whether a media type is one this build can take a reading of.
pub fn is_pdf(media: &str) -> bool {
    media
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case("application/pdf")
}

/// Stands in for a line-end hyphen in the flattened reading. The reading is text, and a NUL
/// in it is replaced by a space before this is placed, so it marks nothing but a break.
const BREAK: u8 = 0;

/// A reading, prepared to be searched.
pub struct Reading {
    /// Whitespace-flattened, a line-end hyphen and the space after it replaced by [`BREAK`].
    marked: Vec<u8>,
    /// The same text with every [`BREAK`] as the reading has it, `- `, for the fast path.
    plain: String,
    /// Every hyphen and space removed, for a test that fails only where an exact one would.
    bare: String,
}

impl Reading {
    pub fn new(text: &str) -> Self {
        let text = text.replace('\0', " ");
        let mut marked = String::with_capacity(text.len());
        let mut words = text.split_whitespace().peekable();
        let mut rest = text.as_str();
        while let Some(w) = words.next() {
            let at = rest.find(w).unwrap_or(0);
            rest = &rest[at + w.len()..];
            marked.push_str(w);
            if words.peek().is_none() {
                break;
            }
            let gap = &rest[..rest
                .find(|c: char| !c.is_whitespace())
                .unwrap_or(rest.len())];
            let broke = w.len() > 1
                && w.ends_with('-')
                && w[..w.len() - 1]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
                && gap.contains('\n');
            if broke {
                marked.pop();
                marked.push(BREAK as char);
            } else {
                marked.push(' ');
            }
        }
        let plain = marked.replace(BREAK as char, "- ");
        let bare = strip(&marked.replace(BREAK as char, ""));
        Self {
            marked: marked.into_bytes(),
            plain,
            bare,
        }
    }

    /// Whether the span is in the reading, whitespace flattened on both sides and a line-end
    /// hyphen read three ways.
    pub fn holds(&self, span: &str) -> bool {
        let span = span.split_whitespace().collect::<Vec<_>>().join(" ");
        if span.is_empty() || self.plain.contains(&span) {
            return true;
        }
        // Every alignment `continues` accepts differs from the span only in hyphens and spaces,
        // so a span absent from `bare` is absent — the answer for nearly every drift.
        if !self.bare.contains(&strip(&span)) {
            return false;
        }
        let s = span.as_bytes();
        (0..self.marked.len()).any(|i| continues(&self.marked, i, s, 0))
    }
}

fn strip(s: &str) -> String {
    s.chars().filter(|&c| c != '-' && c != ' ').collect()
}

/// Whether `s[j..]` is read at `h[i..]`, a [`BREAK`] matching `-`, `- `, or nothing.
fn continues(h: &[u8], mut i: usize, s: &[u8], mut j: usize) -> bool {
    loop {
        if j == s.len() {
            return true;
        }
        let Some(&c) = h.get(i) else { return false };
        if c == BREAK {
            if j > 0 && continues(h, i + 1, s, j) {
                return true;
            }
            if s[j] == b'-' {
                if continues(h, i + 1, s, j + 1) {
                    return true;
                }
                if s.get(j + 1) == Some(&b' ') && continues(h, i + 1, s, j + 2) {
                    return true;
                }
            }
            return false;
        }
        if c != s[j] {
            return false;
        }
        i += 1;
        j += 1;
    }
}

/// The argument that makes this binary the extractor's process rather than a CLI. Not a
/// subcommand: nobody types it, and it is answered before the arguments are parsed.
#[cfg(feature = "pdf-text")]
pub const CHILD: &str = "__read-pdf";

/// How long a PDF may take to read. The largest of the 300 measured above took seconds.
#[cfg(feature = "pdf-text")]
const TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

/// The most text one PDF may give: 64 MiB, a few hundred thousand pages of it.
#[cfg(feature = "pdf-text")]
const MAX_TEXT: u64 = 64 << 20;

/// Take a reading of a PDF, or say why there is none.
///
/// In a process of its own. `pdf-extract` recurses into a document's page tree and its forms
/// without checking for a cycle, so a PDF whose page is its own ancestor runs until it is
/// killed, and one whose form draws itself ends the process it is in. Neither is a panic, and
/// neither can be caught here. The process can: it is ended at [`TIME_LIMIT`], and however it
/// ends is this entry's answer, and the run goes on to the next.
#[cfg(feature = "pdf-text")]
pub fn extract(bytes: &[u8]) -> Result<String, String> {
    // A unit test's binary is not this CLI and cannot be run as it.
    if cfg!(test) {
        return refuse_empty(in_process(bytes)?);
    }
    let exe = std::env::current_exe()
        .map_err(|e| format!("{EXTRACTOR} was not started: finding this binary: {e}"))?;
    let mut child = std::process::Command::new(exe);
    child.arg(CHILD);
    refuse_empty(from_child(child, bytes, TIME_LIMIT)?)
}

/// What the extractor's process does: a PDF on stdin, its text on stdout, exit 0. A document it
/// cannot read is the reason on stdout and exit 1.
#[cfg(feature = "pdf-text")]
pub fn child() -> i32 {
    use std::io::{Read, Write};
    let mut bytes = Vec::new();
    if std::io::stdin().read_to_end(&mut bytes).is_err() {
        return 2;
    }
    let (out, code) = match in_process(&bytes) {
        Ok(text) => (text, 0),
        Err(why) => (why, 1),
    };
    match std::io::stdout().write_all(out.as_bytes()) {
        Ok(()) => code,
        Err(_) => 2,
    }
}

/// `pdf-extract` panics on some malformed fonts rather than returning an error.
#[cfg(feature = "pdf-text")]
fn in_process(bytes: &[u8]) -> Result<String, String> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let read = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes));
    std::panic::set_hook(hook);
    match read {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(e)) => Err(format!("{EXTRACTOR} could not read it: {e}")),
        Err(_) => Err(format!("{EXTRACTOR} failed partway through reading it")),
    }
}

/// Run `child` over `bytes`, and end it at `limit`.
#[cfg(feature = "pdf-text")]
fn from_child(
    mut child: std::process::Command,
    bytes: &[u8],
    limit: std::time::Duration,
) -> Result<String, String> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    let mut child = child
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{EXTRACTOR} was not started: {e}"))?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    std::thread::scope(|s| {
        // Both pipes at once: a document and its text can each outgrow a pipe's buffer.
        s.spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(bytes);
            }
        });
        let said = s.spawn(move || {
            let mut said = Vec::new();
            if let Some(stdout) = stdout {
                // Dropped at the limit, which closes the pipe the child is writing to.
                let _ = stdout.take(MAX_TEXT + 1).read_to_end(&mut said);
            }
            said
        });
        let started = std::time::Instant::now();
        let ended = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if started.elapsed() < limit => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        let said = said.join().unwrap_or_default();
        if said.len() as u64 > MAX_TEXT {
            return Err(format!(
                "{EXTRACTOR} read more than {MAX_TEXT} bytes of text from it"
            ));
        }
        let said = String::from_utf8_lossy(&said).into_owned();
        match ended.map(|status| status.code()) {
            Some(Some(0)) => Ok(said),
            Some(Some(1)) => Err(said),
            Some(_) => Err(format!("{EXTRACTOR} crashed reading it")),
            None => Err(format!(
                "{EXTRACTOR} had not read it after {} s and was stopped",
                limit.as_secs_f32()
            )),
        }
    })
}

/// A build without the `pdf-text` feature links no extractor, and says so rather than
/// recording nothing. Lint needs none: it compares with readings already taken.
#[cfg(not(feature = "pdf-text"))]
pub fn extract(_: &[u8]) -> Result<String, String> {
    Err(
        "this build of yidam links no PDF extractor — it was built without the `pdf-text` \
         feature, which the default build has"
            .to_string(),
    )
}

/// A reading with no letter or digit in it, which is what a scanned page gives.
///
/// Separate from [`extract`] so it is tested in every build — which is why, in a build without
/// `pdf-text`, it is compiled with nothing to call it.
#[cfg_attr(not(feature = "pdf-text"), allow(dead_code))]
pub(crate) fn refuse_empty(text: String) -> Result<String, String> {
    if text.chars().any(char::is_alphanumeric) {
        Ok(text)
    } else {
        Err(format!(
            "{EXTRACTOR} found no text in it — a scanned page has none to read, and a reading \
             of nothing would report every quotation of it as drift"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(unix, feature = "pdf-text"))]
    fn ran(script: &str, limit: std::time::Duration) -> Result<String, String> {
        let mut sh = std::process::Command::new("sh");
        sh.args(["-c", script]);
        from_child(sh, b"in", limit)
    }

    /// Every way the extractor's process can end, each as one entry's answer.
    ///
    /// Only the script that outlasts any limit is given a short one. An abort is slow to be
    /// reported on a CI runner, about 150 ms and once over 500, and a crash that outlasts the
    /// limit is a stop.
    #[test]
    #[cfg(all(unix, feature = "pdf-text"))]
    fn however_the_extractor_ends_it_is_an_answer() {
        assert_eq!(ran("cat", TIME_LIMIT).unwrap(), "in");
        assert_eq!(ran("echo no; exit 1", TIME_LIMIT).unwrap_err(), "no\n");
        assert_eq!(
            ran("kill -ABRT $$", TIME_LIMIT).unwrap_err(),
            format!("{EXTRACTOR} crashed reading it")
        );
        let short = std::time::Duration::from_millis(500);
        assert_eq!(
            ran("exec sleep 600", short).unwrap_err(),
            format!("{EXTRACTOR} had not read it after 0.5 s and was stopped")
        );
    }

    const PAGE: &str =
        "Plan for the Allen-Champaign-Hardin-\nMadison-Shelby-Union Joint Solid Waste\n\
                        Management District. The veto-\ning of this item is in the public inter-\n\
                        est, and the range is 3 - 4 days.";

    #[test]
    fn a_line_end_hyphen_is_read_with_it_without_it_or_as_extracted() {
        let r = Reading::new(PAGE);
        for span in [
            "Allen-Champaign-Hardin-Madison-Shelby-Union",
            "Allen-Champaign-HardinMadison-Shelby-Union",
            "Allen-Champaign-Hardin- Madison-Shelby-Union",
            "The vetoing of this item",
            "in the public interest",
            "Waste Management District",
        ] {
            assert!(r.holds(span), "{span:?}");
        }
    }

    #[test]
    fn a_hyphen_mid_line_is_compared_like_any_character() {
        let r = Reading::new(PAGE);
        for span in [
            "AllenChampaign",
            "Allen Champaign",
            "the range is 3 4 days",
            "the range is 3- 4 days",
            "in the public good",
        ] {
            assert!(!r.holds(span), "{span:?}");
        }
        assert!(r.holds("the range is 3 - 4 days"));
    }

    /// A dash standing alone at a line end is not a hyphen the line broke at: only a letter or
    /// digit before it makes a break, so `3 -\n4` keeps its dash.
    #[test]
    fn a_dash_standing_alone_at_a_line_end_is_not_a_break() {
        let r = Reading::new("from 3 -\n4 days");
        assert!(r.holds("from 3 - 4 days"));
        assert!(!r.holds("from 3 4 days"));
    }

    #[test]
    fn a_span_may_start_or_end_either_side_of_a_break() {
        let r = Reading::new("the inter-\nest rate");
        assert!(r.holds("est rate"));
        assert!(r.holds("interest rate"));
        assert!(r.holds("the inter-"));
        assert!(r.holds("the inter"));
    }

    #[test]
    fn a_nul_in_a_reading_is_a_space_and_not_a_break() {
        let r = Reading::new("public\0interest");
        assert!(r.holds("public interest"));
        assert!(!r.holds("publicinterest"));
    }

    #[test]
    fn a_reading_with_no_letters_is_refused() {
        assert!(refuse_empty("\n\n \u{c}\n".to_string()).is_err());
        assert!(refuse_empty("  .. -- \n".to_string()).is_err());
        assert!(refuse_empty("Item 12".to_string()).is_ok());
    }

    #[test]
    fn only_a_pdf_is_read() {
        assert!(is_pdf("application/pdf"));
        assert!(is_pdf("Application/PDF; charset=binary"));
        assert!(!is_pdf("text/plain"));
        assert!(!is_pdf("application/pdfx"));
    }

    /// A reading names the extractor that produced it, and a name that drifted from the pin
    /// would record a version nobody can reproduce with.
    #[test]
    fn the_extractor_named_is_the_one_pinned() {
        let manifest = include_str!("../Cargo.toml");
        let pin = manifest
            .lines()
            .find(|l| l.starts_with("pdf-extract ="))
            .expect("Cargo.toml declares pdf-extract");
        let version = EXTRACTOR.strip_prefix("pdf-extract ").unwrap();
        assert!(
            pin.contains(&format!("version = \"={version}\"")),
            "EXTRACTOR says {EXTRACTOR:?} and Cargo.toml pins {pin:?}"
        );
    }

    #[cfg(feature = "pdf-text")]
    #[test]
    fn something_that_is_not_a_pdf_is_an_error_and_not_a_panic() {
        let why = extract(b"%PDF-1.7 and then nothing").unwrap_err();
        assert!(why.contains(EXTRACTOR), "{why}");
    }
}
