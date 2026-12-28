//! Editing a catalog entry's frontmatter without rewriting the parts nobody asked to change.
//!
//! # Why this is a textual splice and not a YAML round-trip
//!
//! `yidam_core::yaml::to_string` of a parsed entry would be a correct YAML document and the wrong
//! file. It reorders keys into struct order, drops every comment, re-wraps block scalars,
//! normalises quoting, and renders `used-by` as `used_by` unless every rename is mirrored on
//! the way out. A catalog entry is a hand-written document whose prose *is* the substance —
//! `usgs-nwis.md` carries four paragraphs about what NWIS does not answer — and a fetch that
//! reflowed all of it to record one digest would make every `refresh:` commit unreviewable.
//!
//! So the rule here is: touch the lines that change and no others. Everything this module
//! emits is appended or substituted in place, and a document it cannot edit confidently is
//! one it refuses rather than reformats.
//!
//! # The shape it understands
//!
//! Top-level keys of a frontmatter block, where a key line is unindented and a key's block
//! runs until the next unindented key. That covers every catalog entry in this repository and
//! every one the template scaffolds. It is deliberately not a YAML parser: a document whose
//! frontmatter does not start at byte zero, or whose target key is nested, is refused with a
//! message saying so, because the alternative is an edit that silently lands somewhere else.

use anyhow::{bail, Result};

use crate::cmd::yaml_text::{quoted, reads_bare};
use crate::parse::{
    ArtifactOrigin, ArtifactReading, CatalogArtifact, CatalogLocation, TextReading,
};

/// A document split at the frontmatter, losslessly.
///
/// The three pieces rejoin to exactly the input. That is asserted rather than assumed — see
/// `splitting_is_lossless` — because every edit here is "replace one piece and concatenate",
/// and a split that dropped a byte would corrupt every file it touched in the same way.
struct Split<'a> {
    /// The frontmatter body, between the opening `---\n` and the closing `\n---`.
    front: &'a str,
    /// From the closing `\n---` to the end of the document.
    rest: &'a str,
}

/// Split a catalog entry, or refuse.
///
/// Finds the fences with [`crate::parse::split_frontmatter`], the parser's own rule, so that
/// the block this edits is byte-for-byte the block the parser read. Two functions disagreeing
/// about where frontmatter ends is how an edit lands in prose.
///
/// Unlike the parser it does **not** `trim_start`. The parser tolerates leading blank lines
/// because tolerating them costs it nothing; an editor cannot, because it has to put back
/// what it took apart. A document not starting at `---\n` is refused, and so is a CRLF one:
/// the lines this writes end in `\n`, and splicing them in would leave the entry with two line
/// endings (#1618). An empty block is refused too, since the splice needs a key line to follow.
fn split(text: &str) -> Result<Split<'_>> {
    let split = match crate::parse::split_frontmatter(text) {
        Ok(Some(split)) => split,
        Ok(None) => bail!(
            "this entry has no frontmatter block starting at the first byte, so there is \
             nowhere to record what was obtained. A catalog entry opens with `---` on line 1."
        ),
        Err(_) => bail!("this entry's frontmatter block is never closed by a `---` line"),
    };
    if !text.starts_with("---\n") {
        bail!(
            "this entry's opening `---` line does not end in a bare newline (CRLF line \
             endings, or blanks after the dashes), and the lines this writes do. Save the \
             entry with LF line endings and run this again."
        );
    }
    // The block's last line ending belongs to the closing fence's side, as `\n---` did.
    let Some(front) = split.yaml.strip_suffix('\n') else {
        bail!("this entry's frontmatter block is empty, so there is no key line to write after");
    };
    Ok(Split {
        front,
        rest: &text[split.yaml_offset + front.len()..],
    })
}

fn rejoin(split: &Split<'_>, front: &str) -> String {
    format!("---\n{}{}", front, split.rest)
}

/// Whether a line opens a top-level key.
///
/// Unindented, and containing a `:` before any `#`. A list item (`  - x`) is indented and a
/// comment line is not a key, which is the whole of what has to be distinguished here.
fn is_top_level_key(line: &str) -> bool {
    if line.is_empty() || line.starts_with([' ', '\t', '#', '-']) {
        return false;
    }
    match (line.find(':'), line.find('#')) {
        (Some(colon), Some(hash)) => colon < hash,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// The name a top-level key line declares, or `None` if the line does not declare one.
fn key_name(line: &str) -> Option<&str> {
    is_top_level_key(line).then(|| line.split(':').next().unwrap_or("").trim_end())
}

/// The half-open line range a top-level key occupies, including its block.
///
/// Matched on the key *name* rather than on the line text, because a key and its block can
/// share a line: `used-by: []` is a declared list, and a scan looking for a bare `used-by:`
/// would miss it and leave it behind when `yidam migrate used-by` deletes the others.
fn block_of(lines: &[&str], key: &str) -> Option<std::ops::Range<usize>> {
    let start = lines.iter().position(|l| key_name(l) == Some(key))?;
    let mut end = start + 1;
    while end < lines.len() && !is_top_level_key(lines[end]) {
        end += 1;
    }
    Some(start..end)
}

/// Render one artifact record as the YAML lines a person would have written.
///
/// Field order is the struct's declaration order, which is also the order
/// `journalism/edgar-filings.md` was written in by hand. Matching it means a record this
/// writes and a record an author wrote are indistinguishable in review — which is the
/// property that makes the field safe to keep hand-editing.
///
/// Absent fields are omitted rather than emitted as `null`. `media_type: null` asserts that
/// the media type is known to be nothing, and what is meant is that it was not determined.
fn render(a: &CatalogArtifact) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |k: &str, v: String| {
        out.push(format!(
            "{}{k}: {v}",
            if out.is_empty() { "  - " } else { "    " }
        ));
    };
    if let Some(h) = &a.sha256 {
        push("sha256", h.clone());
    }
    if let Some(b) = a.bytes {
        push("bytes", b.to_string());
    }
    if let Some(m) = &a.media_type {
        push("media_type", quote_if_needed(m));
    }
    if let Some(r) = &a.retrieved {
        push("retrieved", r.clone());
    }
    match &a.from {
        Some(ArtifactOrigin::Location(i)) => push("from", i.to_string()),
        Some(ArtifactOrigin::Url(u)) => push("from", quote_if_needed(u)),
        None => {}
    }
    if let Some(r) = &a.resource {
        push("resource", quote_if_needed(r));
    }
    if let Some(h) = &a.same_text_as {
        push("same_text_as", h.clone());
    }
    if let Some(v) = &a.vault {
        push("vault", quote_if_needed(v));
    }
    if let Some(r) = a.redistributable {
        push("redistributable", r.to_string());
    }
    if let Some(t) = &a.text {
        out.extend(render_text(t, "    "));
    }
    if let Some(readings) = a.readings.as_deref().filter(|r| !r.is_empty()) {
        out.push("    readings:".to_string());
        for r in readings {
            out.extend(render_reading(r, "      "));
        }
    }
    out
}

/// A `text:` reading's nested lines, `indent` being the column its record's keys start at.
fn render_text(t: &TextReading, indent: &str) -> Vec<String> {
    let mut out = vec![format!("{indent}text:")];
    if let Some(h) = &t.sha256 {
        out.push(format!("{indent}  sha256: {h}"));
    }
    if let Some(e) = &t.extractor {
        out.push(format!("{indent}  extractor: {}", quote_if_needed(e)));
    }
    out
}

/// One `readings:` item, `indent` being the column of its list dash.
fn render_reading(r: &ArtifactReading, indent: &str) -> Vec<String> {
    let mut fields = Vec::new();
    if let Some(h) = &r.sha256 {
        fields.push(format!("sha256: {h}"));
    }
    if let Some(m) = &r.media_type {
        fields.push(format!("media_type: {}", quote_if_needed(m)));
    }
    if let Some(m) = &r.member {
        fields.push(format!("member: {}", quote_if_needed(m)));
    }
    if let Some(b) = &r.by {
        fields.push(format!("by: {}", quote_if_needed(b)));
    }
    fields
        .into_iter()
        .enumerate()
        .map(|(i, f)| {
            let lead = if i == 0 { "- " } else { "  " };
            format!("{indent}{lead}{f}")
        })
        .collect()
}

/// Quote a scalar YAML would otherwise read as something else.
///
/// A media type contains `/` and a URL contains `:` — the second is the one that matters,
/// because `from: https://x` is a YAML mapping key error rather than a string. Conservative
/// on purpose: quoting a value that did not need it is invisible, and failing to quote one
/// that did makes the entry unparseable, which takes its citations and its TTL down with it.
/// Past the characters named here, [`reads_bare`] asks the parser.
fn quote_if_needed(v: &str) -> String {
    let plain = !v.contains([':', '#', '{', '}', '[', ']', ',', '&', '*', '\'', '"'])
        && v.parse::<f64>().is_err()
        && reads_bare(v);
    match plain {
        true => v.to_string(),
        false => quoted(v),
    }
}

/// Append artifact records to an entry's `artifacts:` list, creating it if absent.
///
/// Appending rather than replacing, and that is the design rather than an implementation
/// convenience. RFC-0023's record is *what this entry has obtained* — a history, not a
/// current value. A second fetch of a source that has since changed produces a second digest,
/// and both are true: the first names bytes somebody cited, and overwriting it would delete
/// the provenance of every claim resting on it.
///
/// A record whose digest the entry already carries from the same location is skipped, so
/// re-running a fetch that changed nothing changes nothing. That is what makes the command safe
/// to put on a clock. The same bytes from another location are recorded once under it: a
/// Wayback capture equal to its source is the record that says so (#1589). A held record with
/// no `from:` stands for any location, so hand-written history is not doubled.
pub fn append_artifacts(text: &str, records: &[CatalogArtifact]) -> Result<String> {
    if records.is_empty() {
        return Ok(text.to_string());
    }
    let split = split(text)?;
    let lines: Vec<&str> = split.front.split('\n').collect();

    let held = crate::parse::parse_frontmatter(text)
        .artifacts
        .unwrap_or_default();
    let fresh: Vec<&CatalogArtifact> = records
        .iter()
        .filter(|r| match &r.sha256 {
            Some(h) => !held
                .iter()
                .any(|a| a.sha256.as_ref() == Some(h) && (a.from.is_none() || a.from == r.from)),
            None => true,
        })
        .collect();
    if fresh.is_empty() {
        return Ok(text.to_string());
    }

    let mut rendered: Vec<String> = Vec::new();
    for r in fresh {
        rendered.extend(render(r));
    }

    let mut out: Vec<String> = lines.iter().map(|s| (*s).to_string()).collect();
    match block_of(&lines, "artifacts") {
        Some(range) => {
            // Insert at the end of the existing block, before whatever key follows. Trailing
            // blank lines inside the block belong to the *document*, not to the list, so the
            // splice goes above them.
            let mut at = range.end;
            while at > range.start + 1 && out[at - 1].trim().is_empty() {
                at -= 1;
            }
            out.splice(at..at, rendered);
        }
        None => {
            // No list yet. Append at the end of the frontmatter, past any trailing blanks, so
            // the new key sits with the others rather than after a gap.
            let mut at = out.len();
            while at > 0 && out[at - 1].trim().is_empty() {
                at -= 1;
            }
            let mut block = vec!["artifacts:".to_string()];
            block.extend(rendered);
            out.splice(at..at, block);
        }
    }
    Ok(rejoin(&split, &out.join("\n")))
}

/// Append locations to the end of an entry's `location:` list (`catalog fetch --archive`).
///
/// At the end, because a location is named by its index — `--location 1`, an artifact's
/// `from: 1` — and an insertion anywhere else would renumber every one after it. A location
/// the entry already lists, by kind and value, is skipped, so a second `--archive` run that
/// found the same capture changes nothing.
///
/// The items are written at the indent the list already uses, and the result is read back
/// through the parser: an edit that does not yield the list plus these is refused.
pub fn append_locations(text: &str, new: &[CatalogLocation]) -> Result<String> {
    let parsed = crate::parse::parse_frontmatter(text).location;
    let held = parsed.clone().unwrap_or_default();
    let same = |a: &CatalogLocation, b: &CatalogLocation| a.kind == b.kind && a.value == b.value;
    let mut fresh: Vec<&CatalogLocation> = Vec::new();
    for l in new {
        if !held.iter().any(|h| same(h, l)) && !fresh.iter().any(|f| same(f, l)) {
            fresh.push(l);
        }
    }
    if fresh.is_empty() {
        return Ok(text.to_string());
    }
    let split = split(text)?;
    let lines: Vec<&str> = split.front.split('\n').collect();
    let Some(range) = block_of(&lines, "location") else {
        bail!("this entry declares no top-level `location:` list to add to");
    };
    if parsed.is_none() || held.is_empty() {
        bail!("this entry's `location:` is not a list of locations this can add to");
    }
    let indent = lines[range.clone()]
        .iter()
        .skip(1)
        .find_map(|l| {
            let t = l.trim_start_matches(' ');
            t.starts_with("- ").then(|| &l[..l.len() - t.len()])
        })
        .unwrap_or("  ");
    let mut rendered: Vec<String> = Vec::new();
    for l in &fresh {
        let mut fields = vec![
            ("kind", l.kind.as_deref().unwrap_or("")),
            ("value", l.value.as_deref().unwrap_or("")),
        ];
        if let Some(d) = &l.description {
            fields.push(("description", d));
        }
        for (i, (k, v)) in fields.into_iter().enumerate() {
            let lead = if i == 0 { "- " } else { "  " };
            rendered.push(format!("{indent}{lead}{k}: {}", quote_if_needed(v)));
        }
    }
    let mut out: Vec<String> = lines.iter().map(|s| (*s).to_string()).collect();
    let mut at = range.end;
    while at > range.start + 1 && out[at - 1].trim().is_empty() {
        at -= 1;
    }
    out.splice(at..at, rendered);
    let updated = rejoin(&split, &out.join("\n"));

    let after = crate::parse::parse_frontmatter(&updated)
        .location
        .unwrap_or_default();
    let landed = after.len() == held.len() + fresh.len()
        && after.iter().zip(&held).all(|(a, h)| same(a, h))
        && after[held.len()..]
            .iter()
            .zip(&fresh)
            .all(|(a, f)| same(a, f));
    if !landed {
        bail!(
            "adding to this entry's `location:` list would not read back as the list plus the \
             new locations, so it was not written"
        );
    }
    Ok(updated)
}

/// Record a derived reading under the artifact record whose digest is `of` (#1172, #1318).
///
/// `None` when that record already carries a reading of the same media type by the same
/// producer. A reading is of fixed bytes and names what took it, so a second one is not a
/// correction of the first, and replacing it would change what every quotation of the artifact
/// was checked against without the artifact having changed. Taking a reading again is a person
/// deleting the lines, in a diff. A reading by a *different* producer is another reading, and is
/// added beside it.
///
/// The record is found by its `sha256:` line, and the item it belongs to by the list dash two
/// columns left of that key — which holds whether the digest is the item's first key or not,
/// and whatever indent the author used for the list. The reading goes at the end of the record's
/// `readings:` list, which is opened if the record has none. The splice is then read back
/// through the parser, and an edit that did not land on that record is refused rather than
/// written.
pub fn add_reading(text: &str, of: &str, reading: &ArtifactReading) -> Result<Option<String>> {
    let split = split(text)?;
    let lines: Vec<&str> = split.front.split('\n').collect();
    let Some(range) = block_of(&lines, "artifacts") else {
        bail!("this entry declares no `artifacts:` list, so it records no `sha256:{of}`");
    };

    let record_of = |t: &str| {
        crate::parse::parse_frontmatter(t)
            .artifacts
            .unwrap_or_default()
            .into_iter()
            .find(|a| a.sha256.as_deref() == Some(of))
    };
    let already = record_of(text).is_some_and(|a| {
        a.all_readings().iter().any(|r| {
            r.by == reading.by && r.media_type == reading.media_type && r.member == reading.member
        })
    });
    if already {
        return Ok(None);
    }

    let digest_of = |l: &str| -> Option<(usize, String)> {
        let body = l.trim_start();
        let body = body.strip_prefix("- ").map(str::trim_start).unwrap_or(body);
        let v = body.strip_prefix("sha256:")?;
        let v = v
            .split(" #")
            .next()
            .unwrap_or(v)
            .trim()
            .trim_matches(['"', '\'']);
        Some((l.len() - body.len(), v.to_string()))
    };
    let Some((at, col)) = (range.start + 1..range.end)
        .find_map(|i| digest_of(lines[i]).and_then(|(col, h)| (h == of).then_some((i, col))))
    else {
        bail!("this entry's `artifacts:` list records no `sha256:{of}`");
    };
    if col < 2 {
        bail!("the record of `sha256:{of}` is not a list item this can edit");
    }
    let indent_of = |l: &str| l.len() - l.trim_start().len();
    // The record's own keys sit at `col`; the item's dash is two left of that.
    let start = (range.start + 1..=at)
        .rev()
        .find(|&i| indent_of(lines[i]) == col - 2 && lines[i].trim_start().starts_with('-'))
        .ok_or_else(|| anyhow::anyhow!("no list item holds the record of `sha256:{of}`"))?;
    let mut end = at + 1;
    while end < range.end && (lines[end].trim().is_empty() || indent_of(lines[end]) >= col) {
        end += 1;
    }
    while end > at + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let key_at = |l: &str, key: &str| {
        let body = l.trim_start();
        let body = body.strip_prefix("- ").map(str::trim_start).unwrap_or(body);
        l.len() - body.len() == col && body.starts_with(key)
    };

    let mut out: Vec<String> = lines.iter().map(|s| (*s).to_string()).collect();
    match (start..end).find(|&i| key_at(lines[i], "readings:")) {
        Some(open) => {
            // The list runs while lines are indented past the key; the new item goes after it.
            let mut close = open + 1;
            while close < end && (lines[close].trim().is_empty() || indent_of(lines[close]) > col) {
                close += 1;
            }
            while close > open + 1 && lines[close - 1].trim().is_empty() {
                close -= 1;
            }
            let dash = (open + 1..close)
                .map(|i| lines[i])
                .find(|l| l.trim_start().starts_with('-'))
                .map_or(col + 2, indent_of);
            out.splice(close..close, render_reading(reading, &" ".repeat(dash)));
        }
        None => {
            let mut block = vec![format!("{}readings:", " ".repeat(col))];
            block.extend(render_reading(reading, &" ".repeat(col + 2)));
            out.splice(end..end, block);
        }
    }
    let rebuilt = rejoin(&split, &out.join("\n"));

    let landed =
        record_of(&rebuilt).is_some_and(|a| a.readings.unwrap_or_default().contains(reading));
    if !landed {
        bail!(
            "recording the reading of `sha256:{of}` would not have landed on its record, so \
             this entry was left as it is. Add the `readings:` lines to it by hand."
        );
    }
    Ok(Some(rebuilt))
}

/// The 1-based file lines an entry's `used-by` block occupies, or `None` when it declares none.
///
/// For `yidam migrate used-by`, which deletes exactly these lines (RFC-0053 §2.2). Found by
/// [`block_of`], so `used-by: []` is found as well as a list, and narrowed past trailing blank
/// lines: they separate keys, and deleting them would put a whitespace change nobody asked for
/// into the migration's diff.
pub fn used_by_lines(text: &str) -> Result<Option<std::ops::Range<usize>>> {
    let split = split(text)?;
    let lines: Vec<&str> = split.front.split('\n').collect();
    let Some(range) = block_of(&lines, "used-by") else {
        return Ok(None);
    };
    let mut end = range.end;
    while end > range.start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    // Frontmatter line `i` is file line `i + 2`: line 1 is the opening `---`.
    Ok(Some(range.start + 2..end + 2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::yaml_text::AWKWARD;

    const ENTRY: &str = "\
---
name: usgs-nwis
description: Continuous streamflow records.
type: api
obtained: true
location:
  - kind: url_template
    value: https://x/?sites={site}
    description: Instantaneous values.
used-by:
  - ../corpus/gage/canyon-outlet.yml
---

# USGS NWIS

The system of record. **Parameter 00060** is discharge.
";

    fn artifact(sha: &str) -> CatalogArtifact {
        CatalogArtifact {
            sha256: Some(sha.to_string()),
            bytes: Some(30),
            media_type: Some("application/json".to_string()),
            retrieved: Some("2026-09-07".to_string()),
            from: Some(ArtifactOrigin::Location(0)),
            resource: None,
            same_text_as: None,
            vault: None,
            redistributable: None,
            text: None,
            readings: None,
        }
    }

    fn wayback(ts: &str) -> CatalogLocation {
        CatalogLocation {
            members: None,
            commit: None,
            repo: None,
            symbol: None,
            kind: Some("identifier".into()),
            value: Some(format!("wayback:{ts}/https://x/?sites=09380000")),
            description: Some(format!(
                "Location 0, as the Wayback Machine held it on {ts}."
            )),
        }
    }

    /// At the end, so every index an artifact's `from:` names still names the same location.
    /// Every character an escape alone can write, and each first character YAML gives a meaning,
    /// in a block value and in a flow one, which is where the two shapes of record put it.
    #[test]
    fn a_value_reads_back_as_itself_in_either_shape_of_record() {
        use yidam_core::yaml::{from_str, Value};
        let mut wrong = vec![];
        for v in AWKWARD {
            let written = quote_if_needed(v);
            for yaml in [format!("k: {written}\n"), format!("{{ k: {written} }}\n")] {
                let read = from_str::<Value>(&yaml).ok();
                let held = read
                    .as_ref()
                    .and_then(|r| r.get("k"))
                    .and_then(Value::as_str);
                if held != Some(v) || yaml.lines().count() != 1 {
                    wrong.push(yaml);
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        for plain in ["text/csv", "a b.txt", "yidam/0.37.0", "raw-1"] {
            assert_eq!(quote_if_needed(plain), plain);
        }
    }

    #[test]
    fn a_location_is_appended_after_the_ones_the_entry_lists() {
        let out = append_locations(ENTRY, &[wayback("20240102030405")]).unwrap();
        let locs = crate::parse::parse_frontmatter(&out).location.unwrap();
        assert_eq!(locs.len(), 2);
        assert_eq!(locs[0].kind.as_deref(), Some("url_template"));
        assert_eq!(
            locs[1].value.as_deref(),
            Some("wayback:20240102030405/https://x/?sites=09380000")
        );
        assert!(
            out.contains(
                "    description: Instantaneous values.\n  - kind: identifier\n    \
                 value: \"wayback:20240102030405/https://x/?sites=09380000\"\n"
            ),
            "{out}"
        );
        assert!(out.contains("used-by:\n  - ../corpus/gage/canyon-outlet.yml\n"));
        assert!(out.contains("# USGS NWIS"));
    }

    #[test]
    fn a_location_already_listed_is_not_added_twice() {
        let once = append_locations(ENTRY, &[wayback("20240102030405")]).unwrap();
        let again = append_locations(&once, &[wayback("20240102030405")]).unwrap();
        assert_eq!(once, again);
        let twice = append_locations(ENTRY, &[wayback("1"), wayback("1")]).unwrap();
        assert_eq!(
            crate::parse::parse_frontmatter(&twice)
                .location
                .unwrap()
                .len(),
            2
        );
    }

    /// A list written flush with its key takes items at the same column.
    #[test]
    fn a_location_is_written_at_the_lists_own_indent() {
        let flush = ENTRY
            .replace("  - kind: url_template", "- kind: url_template")
            .replace("    value: https://x/?sites", "  value: https://x/?sites")
            .replace("    description: Inst", "  description: Inst");
        let out = append_locations(&flush, &[wayback("2")]).unwrap();
        assert!(out.contains("\n- kind: identifier\n  value: "), "{out}");
        assert_eq!(
            crate::parse::parse_frontmatter(&out)
                .location
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn an_entry_with_no_location_list_is_refused() {
        let none = "---\nname: x\n---\n";
        assert!(append_locations(none, &[wayback("2")]).is_err());
    }

    #[test]
    fn splitting_is_lossless() {
        let s = split(ENTRY).unwrap();
        assert_eq!(rejoin(&s, s.front), ENTRY);
    }

    /// The property the whole module exists for: the prose, the comments, the key order and
    /// the block scalars all survive an edit that records one digest.
    #[test]
    fn appending_an_artifact_leaves_every_other_byte_alone() {
        let out = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        assert!(out.starts_with("---\nname: usgs-nwis\n"));
        assert!(out
            .contains("# USGS NWIS\n\nThe system of record. **Parameter 00060** is discharge.\n"));
        assert!(out.contains("  - kind: url_template\n    value: https://x/?sites={site}\n"));
        assert!(out.contains("used-by:\n  - ../corpus/gage/canyon-outlet.yml\n"));
        assert!(
            out.contains(
                "artifacts:\n  - sha256: aa\n    bytes: 30\n    media_type: application/json\n    \
                 retrieved: 2026-09-07\n    from: 0\n"
            ),
            "{out}"
        );
        // And what it wrote is what the parser reads back.
        let parsed = crate::parse::parse_frontmatter(&out);
        let held = parsed.artifacts.unwrap();
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].sha256.as_deref(), Some("aa"));
        assert_eq!(parsed.name.as_deref(), Some("usgs-nwis"));
        assert_eq!(parsed.used_by.unwrap().len(), 1);
    }

    #[test]
    fn a_second_artifact_joins_the_existing_list() {
        let once = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        let twice = append_artifacts(&once, &[artifact("bb")]).unwrap();
        let held = crate::parse::parse_frontmatter(&twice).artifacts.unwrap();
        assert_eq!(
            held.iter()
                .filter_map(|a| a.sha256.clone())
                .collect::<Vec<_>>(),
            vec!["aa", "bb"]
        );
        assert!(twice.contains("# USGS NWIS"));
    }

    /// What makes the command safe to put on a clock: a re-fetch of unchanged bytes is a
    /// no-op, so it produces no commit rather than an empty one every time it runs.
    #[test]
    fn re_recording_a_digest_already_held_changes_nothing() {
        let once = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        let again = append_artifacts(&once, &[artifact("aa")]).unwrap();
        assert_eq!(once, again);
    }

    /// The same bytes from another location are that location's record: a Wayback capture
    /// equal to its source is recorded under its own index, once (#1589). A held record with
    /// no `from:` stands for every location.
    #[test]
    fn the_same_digest_from_another_location_is_recorded_once() {
        let once = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        let capture = CatalogArtifact {
            from: Some(ArtifactOrigin::Location(1)),
            ..artifact("aa")
        };
        let both = append_artifacts(&once, std::slice::from_ref(&capture)).unwrap();
        let held = crate::parse::parse_frontmatter(&both).artifacts.unwrap();
        assert_eq!(held.len(), 2);
        assert_eq!(held[1].from, Some(ArtifactOrigin::Location(1)));
        assert_eq!(
            append_artifacts(&both, std::slice::from_ref(&capture)).unwrap(),
            both
        );

        let unplaced = append_artifacts(
            ENTRY,
            &[CatalogArtifact {
                from: None,
                ..artifact("aa")
            }],
        )
        .unwrap();
        assert_eq!(append_artifacts(&unplaced, &[capture]).unwrap(), unplaced);
    }

    /// Overwriting would delete the provenance of any claim resting on the older bytes.
    #[test]
    fn a_changed_source_appends_rather_than_replacing() {
        let once = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        let twice = append_artifacts(&once, &[artifact("cc")]).unwrap();
        assert!(twice.contains("sha256: aa"));
        assert!(twice.contains("sha256: cc"));
    }

    #[test]
    fn a_url_origin_is_quoted_so_the_entry_still_parses() {
        let mut a = artifact("aa");
        a.from = Some(ArtifactOrigin::Url("https://x/y?a=1".into()));
        let out = append_artifacts(ENTRY, &[a]).unwrap();
        assert!(out.contains("from: \"https://x/y?a=1\""), "{out}");
        let held = crate::parse::parse_frontmatter(&out).artifacts.unwrap();
        assert!(matches!(held[0].from, Some(ArtifactOrigin::Url(_))));
    }

    /// The verdict is written beside the origin it was compared at, and reads back (#2838).
    #[test]
    fn a_text_verdict_is_written_after_the_origin_and_reads_back() {
        let mut a = artifact(&"b".repeat(64));
        a.same_text_as = Some("a".repeat(64));
        let line = format!("    from: 0\n    same_text_as: {}\n", "a".repeat(64));
        let out = append_artifacts(ENTRY, &[a.clone()]).unwrap();
        assert!(out.contains(&line), "{out}");
        assert_eq!(
            crate::parse::parse_frontmatter(&out).artifacts.unwrap()[0].same_text_as,
            a.same_text_as
        );
    }

    /// A resource is a query or a file name, and a query carries `:` and `?` often enough
    /// that writing it bare would break the entry it is recorded in (#1432).
    #[test]
    fn a_resource_is_written_after_its_origin_and_reads_back() {
        let mut a = artifact("aa");
        a.resource = Some("schedule_e?min_date=2026-01-01&time:local".into());
        let out = append_artifacts(ENTRY, &[a]).unwrap();
        assert!(
            out.contains(
                "    from: 0\n    resource: \"schedule_e?min_date=2026-01-01&time:local\"\n"
            ),
            "{out}"
        );
        let held = crate::parse::parse_frontmatter(&out).artifacts.unwrap();
        assert_eq!(
            held[0].resource.as_deref(),
            Some("schedule_e?min_date=2026-01-01&time:local")
        );
    }

    #[test]
    fn absent_fields_are_omitted_rather_than_written_as_null() {
        let a = CatalogArtifact {
            sha256: Some("aa".into()),
            ..Default::default()
        };
        let out = append_artifacts(ENTRY, &[a]).unwrap();
        assert!(out.contains("  - sha256: aa\n"));
        assert!(!out.contains("null"), "{out}");
    }

    #[test]
    fn an_entry_with_no_frontmatter_is_refused_rather_than_rewritten() {
        let err = append_artifacts("# Just prose\n", &[artifact("aa")]).unwrap_err();
        assert!(err.to_string().contains("no frontmatter"), "{err}");
        let err = append_artifacts("---\nname: x\n", &[artifact("aa")]).unwrap_err();
        assert!(err.to_string().contains("never closed"), "{err}");
    }

    /// A CRLF entry is refused by name rather than as an entry with no frontmatter, which it
    /// has (#1618); and an empty block, which reads, has no line to write after.
    #[test]
    fn a_crlf_or_empty_header_is_refused_for_what_it_is() {
        let crlf = ENTRY.replace('\n', "\r\n");
        let err = append_artifacts(&crlf, &[artifact("aa")]).unwrap_err();
        assert!(err.to_string().contains("CRLF"), "{err}");
        let err = append_artifacts("---\n---\n", &[artifact("aa")]).unwrap_err();
        assert!(err.to_string().contains("empty"), "{err}");
    }

    /// The block ends where the parser's does. A `----:` key at column zero used to close it,
    /// and a record appended after the key list would have landed below that line.
    #[test]
    fn a_line_that_starts_with_three_dashes_is_inside_the_block() {
        let entry = "---\nname: x\n----: y\nobtained: true\n---\n\n# X\n";
        let s = split(entry).unwrap();
        assert_eq!(s.front, "name: x\n----: y\nobtained: true");
        assert_eq!(rejoin(&s, s.front), entry);
    }

    #[test]
    fn the_used_by_block_is_found_by_its_file_lines() {
        // `ENTRY`'s list is lines 10 and 11: the opening `---` is line 1.
        assert_eq!(used_by_lines(ENTRY).unwrap(), Some(10..12));
        let no_list = ENTRY.replace("used-by:\n  - ../corpus/gage/canyon-outlet.yml\n", "");
        assert_eq!(used_by_lines(&no_list).unwrap(), None);
    }

    /// `used-by: []` puts the key and its value on one line, which a scan for a bare
    /// `used-by:` would miss — and the migration has to delete that form too.
    #[test]
    fn an_empty_list_is_still_found() {
        let entry = "---\nname: s\nused-by: []\ntype: paper\n---\n";
        assert_eq!(used_by_lines(entry).unwrap(), Some(3..4));
    }

    /// The blank lines that separate keys are not part of the block, so deleting it leaves
    /// them where they were.
    #[test]
    fn a_blank_line_after_the_list_is_not_part_of_it() {
        let spaced = "---\nname: s\nused-by:\n  - ../corpus/a.yml\n\ntype: paper\n---\n\n# S\n";
        assert_eq!(used_by_lines(spaced).unwrap(), Some(3..5));
    }

    fn reading() -> ArtifactReading {
        ArtifactReading {
            sha256: Some("tt".into()),
            media_type: Some("text/plain".into()),
            member: None,
            by: Some(crate::reading::EXTRACTOR.into()),
        }
    }

    const READ: &str =
        "    readings:\n      - sha256: tt\n        media_type: text/plain\n        \
                        by: pdf-extract 0.12.1\n";

    /// A reading lands on the record it is of, among others, and nothing else moves.
    #[test]
    fn a_reading_is_recorded_under_the_artifact_it_is_of() {
        let held = append_artifacts(ENTRY, &[artifact("aa"), artifact("bb")]).unwrap();
        let out = add_reading(&held, "aa", &reading()).unwrap().unwrap();
        assert_eq!(
            out,
            held.replace(
                "    from: 0\n  - sha256: bb",
                &format!("    from: 0\n{READ}  - sha256: bb")
            ),
            "{out}"
        );
        let parsed = crate::parse::parse_frontmatter(&out).artifacts.unwrap();
        assert_eq!(parsed[0].readings, Some(vec![reading()]));
        assert_eq!(parsed[0].text_reading(), Some(reading()));
        assert_eq!(parsed[1].readings, None);
    }

    /// The last record, followed by a blank line and a key, and a record whose digest is not
    /// its first key under an unindented list — two ways a hand-written list differs.
    #[test]
    fn a_reading_finds_its_record_however_the_list_was_written() {
        let last = "---\nname: s\nartifacts:\n  - sha256: aa\n    bytes: 3\n\ntype: x\n---\n";
        let out = add_reading(last, "aa", &reading()).unwrap().unwrap();
        assert!(
            out.contains(&format!("    bytes: 3\n{READ}\ntype: x\n")),
            "{out}"
        );
        let flush = "---\nname: s\nartifacts:\n- bytes: 3\n  sha256: \"aa\"\n- sha256: bb\n---\n";
        let out = add_reading(flush, "aa", &reading()).unwrap().unwrap();
        assert!(
            out.contains("  sha256: \"aa\"\n  readings:\n    - sha256: tt\n"),
            "{out}"
        );
        let parsed = crate::parse::parse_frontmatter(&out).artifacts.unwrap();
        assert_eq!(parsed[0].readings, Some(vec![reading()]));
        assert_eq!(parsed[1].readings, None);
    }

    /// A reading by a second producer goes beside the first, in the same list.
    #[test]
    fn a_second_reading_joins_the_list() {
        let held = append_artifacts(ENTRY, &[artifact("aa"), artifact("bb")]).unwrap();
        let once = add_reading(&held, "aa", &reading()).unwrap().unwrap();
        let body = ArtifactReading {
            sha256: Some("uu".into()),
            media_type: Some("text/plain".into()),
            member: None,
            by: Some("scholarly@0.1.0/transforms/epmc-body.glu@sha256:77e2".into()),
        };
        let twice = add_reading(&once, "aa", &body).unwrap().unwrap();
        assert!(
            twice.contains(&format!(
                "{READ}      - sha256: uu\n        media_type: text/plain\n        \
                 by: \"scholarly@0.1.0/transforms/epmc-body.glu@sha256:77e2\"\n  - sha256: bb"
            )),
            "{twice}"
        );
        let parsed = crate::parse::parse_frontmatter(&twice).artifacts.unwrap();
        assert_eq!(parsed[0].readings, Some(vec![reading(), body]));
    }

    /// Two members of one zip, unpacked by one step to one media type, are two readings, and
    /// neither is the text a quotation of the zip is compared with (#1351).
    #[test]
    fn each_member_of_an_archive_is_its_own_reading() {
        let held = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        let member = |path: &str, sha: &str| ArtifactReading {
            sha256: Some(sha.into()),
            media_type: Some("text/plain".into()),
            member: Some(path.into()),
            by: Some(super::super::member::UNPACKER.into()),
        };
        let list = member("oh2010.sf1.prd.packinglist.txt", "p1");
        let once = add_reading(&held, "aa", &list).unwrap().unwrap();
        assert!(
            once.contains(
                "      - sha256: p1\n        media_type: text/plain\n        \
                 member: oh2010.sf1.prd.packinglist.txt\n        by: unzip\n"
            ),
            "{once}"
        );
        let other = member("readme.txt", "p2");
        let twice = add_reading(&once, "aa", &other).unwrap().unwrap();
        assert_eq!(add_reading(&twice, "aa", &other).unwrap(), None);
        let parsed = crate::parse::parse_frontmatter(&twice).artifacts.unwrap();
        assert_eq!(parsed[0].readings, Some(vec![list, other]));
        assert_eq!(parsed[0].text_reading(), None);
    }

    /// A reading already taken is not replaced: it would change what a quotation was checked
    /// against with the artifact unchanged. That holds for one recorded as `text:`, too.
    #[test]
    fn a_record_that_has_a_reading_keeps_it() {
        let held = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        let once = add_reading(&held, "aa", &reading()).unwrap().unwrap();
        assert_eq!(add_reading(&once, "aa", &reading()).unwrap(), None);

        let mut a = artifact("aa");
        a.text = Some(TextReading {
            sha256: Some("old".into()),
            extractor: Some(crate::reading::EXTRACTOR.into()),
        });
        let held = append_artifacts(ENTRY, &[a]).unwrap();
        assert!(held.contains("    text:\n      sha256: old\n"), "{held}");
        assert_eq!(add_reading(&held, "aa", &reading()).unwrap(), None);
    }

    #[test]
    fn a_reading_of_a_digest_not_recorded_is_refused() {
        let held = append_artifacts(ENTRY, &[artifact("aa")]).unwrap();
        let err = add_reading(&held, "zz", &reading()).unwrap_err();
        assert!(err.to_string().contains("records no `sha256:zz`"), "{err}");
        let err = add_reading(ENTRY, "aa", &reading()).unwrap_err();
        assert!(err.to_string().contains("no `artifacts:` list"), "{err}");
    }

    /// A shape the splice misreads is caught by reading the result back, not written.
    #[test]
    fn a_splice_that_would_land_elsewhere_is_refused() {
        let odd = "---\nname: s\nartifacts:\n  - {bytes: 3}\n    sha256: aa\n---\n";
        assert!(add_reading(odd, "aa", &reading()).is_err());
    }

    #[test]
    fn a_key_line_is_distinguished_from_a_list_item_and_a_comment() {
        assert!(is_top_level_key("used-by:"));
        assert!(is_top_level_key("name: x"));
        assert!(!is_top_level_key("  - kind: url"));
        assert!(!is_top_level_key("# used-by: not a key"));
        assert!(!is_top_level_key("just prose"));
        assert!(!is_top_level_key(""));
    }
}
