//! `yidam sangha` — who the electors are, what they argued, and what was settled.
//!
//! Collective mode is the most distinctive thing a derived repository can do and the least
//! visible: the electors live in a markdown table, the arguments in one directory, the
//! settlements in another, and the branch namespace that ties them together
//! (`ma/<elector>`, `rigpa/<evolution>`) is only legible to `git for-each-ref`. Reading any
//! of it means opening four files and holding the naming convention in your head.
//!
//! This report holds the convention instead. It is deliberately a *report* rather than a
//! check: nothing here gates, and the lint checks that do gate on the sangha
//! (`resolution-annotation-*`) stay where they are. What this answers is "who is in this,
//! and what have they said" — which is navigation, and which no command answered.
//!
//! Read-only, and that is a constitutional limit rather than a scoping one. Article V
//! confines synthesis to resolution events, so a tool that *wrote* a position or drafted a
//! resolution would be performing one outside the protocol that routes them.
//!
//! `yidam dispatch` (#477) is not an exception to that. The elector writes the position; the
//! tool only proposes it on `propose/elector/*`, and it reaches a seat when whoever answers for
//! the seat takes it. Nothing there moves a `ma/*` branch or drafts a resolution.

use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;

use crate::paths::yidam_sangha_dir;

/// A recognized elector: someone maintaining a `ma/<name>` branch.
///
/// The attestation fields (`kind` through `key`) are RFC-0012's proposal 1 and every one of
/// them is optional, because a registry written before the columns existed is the state every
/// derived repository is in. An empty field means the registry does not say, which is a
/// different fact from *there is nothing to say* and is reported as itself.
#[derive(Debug, serde::Serialize)]
pub struct Elector {
    pub name: String,
    pub branch: String,
    /// The `Role` cell, verbatim — markdown and all. It is prose written for a reader.
    pub role: String,
    /// `agent`, `human`, or empty. The one field that says which of the other three a
    /// reader should expect to be filled in.
    pub kind: String,
    /// What produced this elector's positions, for an agent seat: `claude-opus-4-8`.
    pub model: String,
    /// The model's version, where the model name does not carry it.
    pub version: String,
    /// A hash of the agent's operative configuration, never the configuration — see
    /// RFC-0012's open question on granularity.
    pub config: String,
    /// The seat's SSH public key, in `authorized_keys` form: `ssh-ed25519 AAAA…`.
    ///
    /// **This is the trust root, not a fingerprint.** A fingerprint records a key; a key
    /// verifies a signature, and [`crate::cmd::lint::attest`] generates the allowed-signers
    /// file `git verify-commit` reads out of exactly this column. A seat with none declares
    /// its commits unverifiable and the check finds nothing to verify.
    pub key: String,
    /// Whether the branch exists, local or remote-tracking.
    ///
    /// A registered elector whose branch is gone is not an error here — it is the state
    /// the file and the refs are in, and reporting it is the point.
    pub branch_present: bool,
}

/// One elector's stated position on one question.
#[derive(Debug, serde::Serialize)]
pub struct Position {
    /// Repository-relative path.
    pub file: String,
    /// The registered elector whose name prefixes the filename, or empty when none does.
    pub elector: String,
    /// The rest of the stem — the `rigpa/<evolution>` a resolution would carry.
    pub question: String,
}

/// One settled resolution record.
#[derive(Debug, serde::Serialize)]
pub struct Resolution {
    pub file: String,
    /// The `evolution:` frontmatter field, falling back to the filename stem.
    pub evolution: String,
    /// The `date:` frontmatter field, or empty.
    pub date: String,
    /// The `ma/*` tips the resolution records having read, verbatim.
    pub tips: Vec<String>,
    /// The elector seat that executed the synthesis — `synthesized-by:`, or empty.
    ///
    /// One field, and a list where a synthesis was genuinely joint. It is the only thing in a
    /// resolution that names a *seat* rather than a branch that was read: in the repository
    /// that has run this protocol, all 126 commits across three elector branches carry the
    /// operator's git author, so nothing else in the record or in git tells the auditor's
    /// position from the owner's.
    pub synthesized_by: Vec<String>,
    /// The `independence:` field, verbatim — or empty where the record carries none.
    ///
    /// **Verbatim, and not parsed into the vocabulary here.** PROTOCOL.md draws it from a
    /// closed set of three, and a value outside that set is a finding
    /// (`resolution-independence-mismatch`) rather than something for this reader to
    /// normalize away. Narrowing it to an enum at the parse boundary would turn a misspelt
    /// `distinct_seats` into an absent field, which reads downstream as the one state the
    /// amendment says a consumer must not confuse with the others.
    pub independence: String,
    /// The `rounds:` field, verbatim — or empty where the record carries none.
    ///
    /// **Verbatim for the reason `independence` is.** PROTOCOL.md asks for a count of how many
    /// times the loop ran, and `rounds: two` or `rounds: 0` is a finding
    /// (`resolution-deliberation-unrecorded`) rather than a value this reader should round to a
    /// number or drop. Parsing it into an integer here would turn a malformed count into an
    /// absent one, and the check could no longer say which of the two the record did.
    pub rounds: String,
    /// The `positions:` the record names as having been read, verbatim — `positions/<elector>-<question>.md`.
    ///
    /// With `rounds`, this is what makes Article III checkable rather than asserted: `tips`
    /// says which commits were read, and this says which claims were contested and by whom.
    pub positions: Vec<String>,
    /// Whether `rigpa/<evolution>` still exists.
    pub branch_present: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct SanghaReport {
    /// Whether this repository runs collective governance at all.
    ///
    /// Keyed on *registered electors*, not on the directory: the template ships
    /// `sangha/` with a placeholder table, so a directory test would report every derived
    /// repository as collective from its genesis commit.
    pub collective: bool,
    pub electors: Vec<Elector>,
    pub positions: Vec<Position>,
    pub resolutions: Vec<Resolution>,
    /// Why git could not list the branches, where it could not: every `branch_present` is then
    /// false because it was not read (#3138).
    #[serde(skip)]
    pub unread: Option<String>,
}

/// One row of a markdown table, cells trimmed of whitespace and pipes.
fn table_cells(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.starts_with('|') {
        return None;
    }
    Some(
        t.trim_matches('|')
            .split('|')
            .map(|c| c.trim().to_string())
            .collect(),
    )
}

/// `` `ma/auditor` `` → `ma/auditor`
fn unquote(cell: &str) -> String {
    cell.trim().trim_matches('`').trim().to_string()
}

/// A cell that is only a dash is a written blank, and reads as one.
///
/// RFC-0012's table spells a human elector's agent fields `—`, so a parser that took the cell
/// verbatim would report an em dash as this seat's model.
fn optional(cell: &str) -> String {
    let v = unquote(cell);
    if v.chars().all(|c| matches!(c, '-' | '–' | '—' | '*' | ' ')) {
        return String::new();
    }
    v
}

/// A header cell reduced to the word that names its column: `Key (fpr)` → `key`.
fn column_word(cell: &str) -> String {
    unquote(cell)
        .to_ascii_lowercase()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// One registry row, as written.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ElectorRow {
    pub name: String,
    pub branch: String,
    pub role: String,
    pub kind: String,
    pub model: String,
    pub version: String,
    pub config: String,
    /// What `config` is a hash of, in the registrant's words (#2610). Blank for a seat `yidam
    /// dispatch` runs, whose declaration fixes it, and in every registry older than the column.
    pub covers: String,
    pub key: String,
}

/// Parse the elector table out of `electors.md`.
///
/// **A row is an elector when its branch cell names a `ma/*` ref**, which is what
/// PROTOCOL.md defines an elector as — not when the row merely exists. That rule is what
/// skips the template's `*(no electors registered yet)*` placeholder without special-casing
/// the placeholder's wording, which a derived repository is free to rewrite.
///
/// **Columns are found by their header, not by their position.** The table was three columns
/// wide until RFC-0012 and is eight wide after it, and a derived repository is free to order
/// them however it likes or to carry a column of its own — so a positional reader would have
/// silently reported one registry's `Role` as another's `Model`. `Name` and `Branch` keep
/// their positional reading as a fallback, which is what lets a table with no header row at
/// all still register its electors.
pub(crate) fn parse_electors(text: &str) -> Vec<ElectorRow> {
    let mut columns: Option<std::collections::HashMap<String, usize>> = None;
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(cells) = table_cells(line) else {
            continue;
        };
        if cells.len() < 2 {
            continue;
        }
        // The header is the row that names both of the two columns every registry has. It is
        // recognized before the `ma/*` test below rejects it, since a header names no branch.
        let words: Vec<String> = cells.iter().map(|c| column_word(c)).collect();
        if columns.is_none()
            && words.iter().any(|w| w == "name")
            && words.iter().any(|w| w == "branch")
        {
            columns = Some(
                words
                    .into_iter()
                    .enumerate()
                    .filter(|(_, w)| !w.is_empty())
                    .map(|(i, w)| (w, i))
                    .collect(),
            );
            continue;
        }

        let at = |column: &str, fallback: Option<usize>| -> Option<&String> {
            let i = columns
                .as_ref()
                .and_then(|c| c.get(column).copied())
                .or(fallback)?;
            cells.get(i)
        };
        let name = at("name", Some(0)).map(|c| unquote(c)).unwrap_or_default();
        let branch = at("branch", Some(1))
            .map(|c| unquote(c))
            .unwrap_or_default();
        if !branch.starts_with("ma/") {
            continue;
        }
        let cell = |column: &str, fallback: Option<usize>| {
            at(column, fallback)
                .map(|c| optional(c))
                .unwrap_or_default()
        };
        out.push(ElectorRow {
            name,
            branch,
            role: at("role", Some(2)).cloned().unwrap_or_default(),
            kind: cell("kind", None),
            model: cell("model", None),
            version: cell("version", None),
            config: cell("config", None),
            covers: cell("covers", None),
            key: cell("key", None),
        });
    }
    out
}

/// Split `advocate-budget-premise` given the registered elector names.
///
/// Longest name first, so an elector named `auditor` cannot claim a file belonging to one
/// named `auditor-general`. A file matching nobody keeps its whole stem as the question and
/// reports an empty elector — which is the honest answer for a position filed under a name
/// the table does not carry.
pub(crate) fn split_position(stem: &str, electors: &[String]) -> (String, String) {
    let mut names: Vec<&String> = electors.iter().collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for name in names {
        if let Some(rest) = stem.strip_prefix(name.as_str()) {
            if let Some(question) = rest.strip_prefix('-') {
                return (name.clone(), question.to_string());
            }
        }
    }
    (String::new(), stem.to_string())
}

/// Split a recorded `ma/<elector>@<object-id>` without consulting today's refs.
/// The separator is reserved even though Git allows @ in branch names.
/// Git accepts unique abbreviations from four hex digits up to the repository's
/// full object ID. The historical audit checks the actual commit in this clone.
pub(crate) fn parse_tip(tip: &str) -> Option<(&str, &str)> {
    let (branch, hash) = tip.split_once('@')?;
    let seat = branch.strip_prefix("ma/")?;
    if !(4..=64).contains(&hash.len()) || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // Keep valid nested branches, but reject impossible Git ref components.
    if seat.ends_with('.')
        || seat.contains("..")
        || seat.contains([' ', '~', '^', ':', '?', '*', '[', '\\'])
        || seat.bytes().any(|b| b.is_ascii_control())
        || seat
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.') || part.ends_with(".lock"))
    {
        return None;
    }
    Some((branch, hash))
}

/// What a resolution record's frontmatter says about itself.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct RecordHead {
    pub evolution: String,
    pub date: String,
    pub tips: Vec<String>,
    pub synthesized_by: Vec<String>,
    pub independence: String,
    pub rounds: String,
    /// Distinguish an empty reading list from a record predating the field.
    pub positions_declared: bool,
    pub positions: Vec<String>,
}

/// The evolution a resolution record names, from its text and path: the `evolution:` field,
/// falling back to the filename stem.
///
/// The one derivation of [`Resolution::evolution`]. [`crate::cmd::lint::scope`] asks it of a
/// record's past revisions, where there is no file on disk to read, and a second derivation
/// would let the past and the present disagree about which resolution a record is.
pub(crate) fn evolution_of(path: &str, text: &str) -> String {
    evolution_or_stem(parse_resolution(text).evolution, Path::new(path))
}

fn evolution_or_stem(declared: String, path: &Path) -> String {
    if declared.is_empty() {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string()
    } else {
        declared
    }
}

/// Read a resolution record's frontmatter.
///
/// Hand-rolled rather than `serde_yaml`, because a resolution record's frontmatter is
/// authored prose and a malformed one should cost the field it malformed, not the whole
/// report.
///
/// `tips:`, `synthesized-by:` and `positions:` are all list-or-scalar: `synthesized-by: ma/auditor` is the
/// common case and a list is what a jointly authored synthesis writes. Reading only one shape
/// would silently drop the other, and dropping it here reads downstream as *no seat executed
/// this* — which is the finding the field exists to make, so it must not be producible by a
/// parser.
pub(super) fn parse_resolution(text: &str) -> RecordHead {
    let Ok(Some(split)) = crate::parse::split_frontmatter(text.trim_start()) else {
        return RecordHead::default();
    };
    let mut head = RecordHead::default();
    // Which list a bare `- item` belongs to, if any.
    let mut list: Option<&'static str> = None;
    for line in split.yaml.lines() {
        if let Some(v) = line.strip_prefix("evolution:") {
            head.evolution = unquote(v);
            list = None;
        } else if let Some(v) = line.strip_prefix("date:") {
            head.date = unquote(v);
            list = None;
        } else if let Some(v) = line.strip_prefix("independence:") {
            head.independence = unquote(v);
            list = None;
        } else if let Some(v) = line.strip_prefix("rounds:") {
            head.rounds = unquote(v);
            list = None;
        } else if let Some(v) = line.strip_prefix("positions:") {
            head.positions_declared = true;
            list = Some("positions");
            let v = unquote(v);
            if !v.is_empty() {
                head.positions.push(v);
            }
        } else if let Some(v) = line.strip_prefix("synthesized-by:") {
            list = Some("synthesized_by");
            let v = unquote(v);
            if !v.is_empty() {
                head.synthesized_by.push(v);
            }
        } else if let Some(v) = line.strip_prefix("tips:") {
            list = Some("tips");
            let v = unquote(v);
            if !v.is_empty() {
                head.tips.push(v);
            }
        } else if let Some(key) = list {
            match line.trim_start().strip_prefix("- ") {
                Some(item) => match key {
                    "tips" => head.tips.push(unquote(item)),
                    "positions" => head.positions.push(unquote(item)),
                    _ => head.synthesized_by.push(unquote(item)),
                },
                // Any other top-level key ends the list.
                None if !line.starts_with(' ') && !line.trim().is_empty() => list = None,
                None => {}
            }
        }
    }
    head
}

fn md_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = crate::walk::walk_md_files(dir)
        .into_iter()
        .filter(|p| p.file_name().and_then(|n| n.to_str()) != Some("README.md"))
        .collect();
    files.sort();
    files
}

fn rel(root: &Path, path: &Path) -> String {
    crate::paths::slash(path.strip_prefix(root).unwrap_or(path))
}

pub(crate) fn sangha_data(root: &Path) -> SanghaReport {
    let dir = yidam_sangha_dir(root);

    let (listed, unread) = match crate::cmd::lint::unread::phase_refs(root) {
        Ok(refs) => (refs, None),
        Err(why) => (Vec::new(), Some(why.to_string())),
    };
    let refs: std::collections::BTreeSet<String> = listed.into_iter().map(|p| p.name).collect();

    let electors: Vec<Elector> =
        parse_electors(&std::fs::read_to_string(dir.join("electors.md")).unwrap_or_default())
            .into_iter()
            .map(|r| Elector {
                branch_present: refs.contains(&r.branch),
                name: r.name,
                branch: r.branch,
                role: r.role,
                kind: r.kind,
                model: r.model,
                version: r.version,
                config: r.config,
                key: r.key,
            })
            .collect();

    let names: Vec<String> = electors.iter().map(|e| e.name.clone()).collect();

    let positions = md_files(&dir.join("positions"))
        .iter()
        .map(|p| {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            let (elector, question) = split_position(stem, &names);
            Position {
                file: rel(root, p),
                elector,
                question,
            }
        })
        .collect();

    let resolutions = md_files(&dir.join("resolutions"))
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(p).unwrap_or_default();
            let mut head = parse_resolution(&text);
            let evolution = evolution_or_stem(std::mem::take(&mut head.evolution), p);
            Resolution {
                branch_present: refs.contains(&format!("rigpa/{evolution}")),
                file: rel(root, p),
                evolution,
                date: head.date,
                tips: head.tips,
                synthesized_by: head.synthesized_by,
                independence: head.independence,
                rounds: head.rounds,
                positions: head.positions,
            }
        })
        .collect();

    SanghaReport {
        collective: !electors.is_empty(),
        electors,
        positions,
        resolutions,
        unread,
    }
}

pub(crate) fn render_sangha(r: &SanghaReport) -> String {
    if !r.collective {
        return "No registered electors — this repository is not in collective mode.\n\
                Register one by opening a `ma/<name>` branch and adding it to \
                `.yidam/sangha/electors.md`."
            .to_string();
    }

    let mut out = String::new();
    let _ = writeln!(out, "Electors ({})", r.electors.len());
    for e in &r.electors {
        let mark = if e.branch_present {
            ""
        } else {
            "  (no branch)"
        };
        let held = r.positions.iter().filter(|p| p.elector == e.name).count();
        let _ = writeln!(
            out,
            "  {} — {}{}, {held} position(s)",
            e.name, e.branch, mark
        );
        // What the seat is, on its own line and only when the registry says. A row with no
        // attestation prints exactly what it printed before RFC-0012's columns existed, which
        // is every row in every registry written until one is filled in.
        let attested: Vec<String> = [
            (&e.kind, ""),
            (&e.model, ""),
            (&e.version, "v"),
            (&e.config, "config "),
        ]
        .into_iter()
        .filter(|(v, _)| !v.is_empty())
        .map(|(v, prefix)| format!("{prefix}{v}"))
        .chain(
            // The key itself is public and long; what a reader wants here is whether the seat
            // binds one, which is what decides whether its commits are verified at all.
            (!e.key.is_empty()).then(|| "key bound".to_string()),
        )
        .collect();
        if !attested.is_empty() {
            let _ = writeln!(out, "      {}", attested.join(" · "));
        }
    }

    let orphans = r.positions.iter().filter(|p| p.elector.is_empty()).count();
    let _ = write!(
        out,
        "\nPositions ({}){}\n",
        r.positions.len(),
        if orphans > 0 {
            format!(" — {orphans} filed under no registered elector")
        } else {
            String::new()
        }
    );

    let _ = write!(out, "\nResolutions ({})\n", r.resolutions.len());
    for res in &r.resolutions {
        let date = if res.date.is_empty() {
            "—"
        } else {
            &res.date
        };
        // The seat is shown where the record names one, and its absence is shown too — a
        // resolution whose executor is unrecorded is the state this field exists to make
        // visible, and a blank would read as a rendering gap rather than a finding.
        let by = if res.synthesized_by.is_empty() {
            "no seat recorded".to_string()
        } else {
            format!("by {}", res.synthesized_by.join(", "))
        };
        let _ = writeln!(
            out,
            "  {} — {date}, {} tip(s) read, {by}",
            res.evolution,
            res.tips.len()
        );
    }
    out.trim_end().to_string()
}

/// Report the sangha: electors, positions, resolutions.
pub fn sangha(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let data = sangha_data(&root);
    if let Some(why) = &data.unread {
        crate::stderr::log_line!(
            "warning: git could not be asked for the branches, so each is reported absent: {why}"
        );
    }
    crate::report::finish(&root, format, data, |r| println!("{}", render_sangha(r)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The template's placeholder row is not an elector, and nothing about the placeholder's
    /// wording is what excludes it — the branch cell is.
    #[test]
    fn the_shipped_placeholder_registers_nobody() {
        let text = "| Name | Branch | Role |\n\
                    |------|--------|------|\n\
                    | *(no electors registered yet)* | | |\n";
        assert!(parse_electors(text).is_empty());
        // And the header/separator rows are not electors either.
        assert!(parse_electors("| Name | Branch |\n|---|---|\n").is_empty());
    }

    #[test]
    fn a_registered_elector_is_read_with_its_role() {
        let text = "| Name | Branch | Role |\n\
                    |------|--------|------|\n\
                    | `auditor` | `ma/auditor` | Holds a verification position. |\n\
                    | `advocate` | `ma/advocate` | Rapid response. |\n";
        let rows = parse_electors(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "auditor");
        assert_eq!(rows[0].branch, "ma/auditor");
        assert_eq!(rows[0].role, "Holds a verification position.");
        // A three-column registry — every registry written before RFC-0012 — reads with its
        // attestation empty rather than failing to read at all.
        assert_eq!(rows[0].model, "");
        assert_eq!(rows[0].key, "");
    }

    /// RFC-0012's proposal 1, read off the table it specifies.
    #[test]
    fn an_attested_row_is_read_column_by_column() {
        let text = "| Name | Branch | Role | Kind | Model | Version | Config | Key |\n\
                    |---|---|---|---|---|---|---|---|\n\
                    | `aria` | `ma/aria` | Investigator | agent | claude-opus-4-8 | 4.8 | \
                    `sha256:abc` | `ssh-ed25519 AAAAC3Nz` |\n\
                    | `okafor` | `ma/okafor` | Domain lead | human | — | — | — | \
                    `ssh-ed25519 AAAAC3Nq` |\n";
        let rows = parse_electors(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, "agent");
        assert_eq!(rows[0].model, "claude-opus-4-8");
        assert_eq!(rows[0].version, "4.8");
        assert_eq!(rows[0].config, "sha256:abc");
        assert_eq!(rows[0].key, "ssh-ed25519 AAAAC3Nz");
        // A human elector leaves the agent fields blank, and the table spells blank `—`. An
        // em dash read as a model would attest a seat to a punctuation mark.
        assert_eq!(rows[1].kind, "human");
        assert_eq!(rows[1].model, "");
        assert_eq!(rows[1].version, "");
        assert_eq!(rows[1].config, "");
        assert_eq!(rows[1].key, "ssh-ed25519 AAAAC3Nq");
    }

    /// #2610's column, and a registry written before it reads with that one cell empty.
    #[test]
    fn what_a_config_hash_covers_is_read_from_its_own_column() {
        let text = "| Name | Branch | Config | Covers | Key |\n|---|---|---|---|---|\n\
                    | `aria` | `ma/aria` | `c0ffee1` | system prompt and tools | — |\n\
                    | `okafor` | `ma/okafor` | — | — | — |\n";
        let rows = parse_electors(text);
        assert_eq!(rows[0].covers, "system prompt and tools");
        assert_eq!(rows[0].config, "c0ffee1");
        assert_eq!(rows[1].covers, "");
        let old =
            parse_electors("| Name | Branch | Config |\n|---|---|---|\n| a | ma/a | c0ffee1 |\n");
        assert_eq!(
            (old[0].config.as_str(), old[0].covers.as_str()),
            ("c0ffee1", "")
        );
    }

    /// The columns are found by name. A registry that orders them differently — or carries one
    /// of its own — is read correctly, and a positional reader would have reported this row's
    /// role as its model.
    #[test]
    fn columns_are_found_by_header_not_by_position() {
        let text = "| Name | Branch | Key | Notes | Role | Model |\n\
                    |---|---|---|---|---|---|\n\
                    | `aria` | `ma/aria` | `ssh-ed25519 AAAA` | whatever | Investigator | \
                    claude-opus-4-8 |\n";
        let rows = parse_electors(text);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].role, "Investigator");
        assert_eq!(rows[0].model, "claude-opus-4-8");
        assert_eq!(rows[0].key, "ssh-ed25519 AAAA");
    }

    /// `Key (fpr)` is how RFC-0012 first spelled the column, and a registry may still carry
    /// that heading. The header match reads the word, not the parenthetical.
    #[test]
    fn a_qualified_header_still_names_its_column() {
        let text = "| Name | Branch | Role | Key (fpr) |\n\
                    |---|---|---|---|\n\
                    | `aria` | `ma/aria` | Investigator | `ssh-ed25519 AAAA` |\n";
        assert_eq!(parse_electors(text)[0].key, "ssh-ed25519 AAAA");
    }

    /// A row naming a branch outside `ma/*` is not an elector — that is the definition
    /// PROTOCOL.md gives, and the only rule this parser applies.
    #[test]
    fn a_row_whose_branch_is_not_a_ma_ref_is_not_an_elector() {
        let text = "| `someone` | `rigpa/thing` | Not an elector |\n";
        assert!(parse_electors(text).is_empty());
    }

    #[test]
    fn a_longer_elector_name_wins_the_prefix() {
        let electors = vec!["auditor".to_string(), "auditor-general".to_string()];
        assert_eq!(
            split_position("auditor-general-budget", &electors),
            ("auditor-general".to_string(), "budget".to_string())
        );
        assert_eq!(
            split_position("auditor-budget", &electors),
            ("auditor".to_string(), "budget".to_string())
        );
    }

    /// A position filed under a name the table does not carry keeps its whole stem and
    /// reports no elector. Silently attributing it to the nearest match would be worse.
    #[test]
    fn a_position_matching_nobody_is_unattributed() {
        let (elector, question) = split_position("stranger-thing", &["auditor".to_string()]);
        assert_eq!(elector, "");
        assert_eq!(question, "stranger-thing");
    }

    #[test]
    fn a_resolution_record_yields_its_evolution_date_and_tips() {
        let text = "---\n\
                    evolution: appointment-reach\n\
                    date: 2026-08-16\n\
                    synthesized-by: ma/auditor\n\
                    tips:\n  \
                      - ma/goedelsoup@0b12292\n  \
                      - ma/auditor@483228e\n\
                    ---\n\n## What was resolved\n";
        let head = parse_resolution(text);
        assert_eq!(head.evolution, "appointment-reach");
        assert_eq!(head.date, "2026-08-16");
        assert_eq!(head.tips, ["ma/goedelsoup@0b12292", "ma/auditor@483228e"]);
        assert_eq!(head.synthesized_by, ["ma/auditor"]);

        // The same record saved with CRLF reads the same (#1618).
        let crlf = parse_resolution(&text.replace('\n', "\r\n"));
        assert_eq!(crlf.evolution, "appointment-reach");
        assert_eq!(crlf.date, "2026-08-16");
        assert_eq!(crlf.tips, ["ma/goedelsoup@0b12292", "ma/auditor@483228e"]);
        assert_eq!(crlf.synthesized_by, ["ma/auditor"]);
    }

    /// A jointly authored synthesis names every seat, and the scalar spelling is the common
    /// case — reading only one shape would drop the other, and a dropped seat reads exactly
    /// like a record that never named one.
    #[test]
    fn synthesized_by_is_read_as_a_list_or_a_scalar() {
        let listed = parse_resolution(
            "---\nevolution: e\nsynthesized-by:\n  - ma/auditor\n  - ma/advocate\ntips:\n  - ma/x@1\n---\n",
        );
        assert_eq!(listed.synthesized_by, ["ma/auditor", "ma/advocate"]);
        assert_eq!(listed.tips, ["ma/x@1"], "the following list was absorbed");

        let scalar = parse_resolution("---\nevolution: e\nsynthesized-by: ma/auditor\n---\n");
        assert_eq!(scalar.synthesized_by, ["ma/auditor"]);
    }

    /// A record with no `synthesized-by` reports none rather than guessing one. Every record
    /// written before the field existed is this case, and inventing a seat for them would put
    /// a name on an act nobody attested.
    #[test]
    fn a_record_naming_no_seat_reports_none() {
        let head =
            parse_resolution("---\nevolution: e\ndate: 2026-01-01\ntips:\n  - ma/x@1\n---\n");
        assert!(head.synthesized_by.is_empty(), "{head:?}");
        assert_eq!(head.tips, ["ma/x@1"]);
    }

    /// `independence:` is read, and a value outside the vocabulary is read too.
    ///
    /// The parser's job is to say what the record carries, not to judge it. Dropping a
    /// misspelt value here would hand the check an empty string, which the amendment reads as
    /// *the record states nothing* — a different fact from *the record states something
    /// wrong*, and the check reports them differently.
    #[test]
    fn independence_is_read_verbatim_including_a_value_outside_the_vocabulary() {
        let stated = parse_resolution(
            "---\nevolution: e\nindependence: shared-configuration\ntips:\n  - ma/x@1\n---\n",
        );
        assert_eq!(stated.independence, "shared-configuration");
        assert_eq!(stated.tips, ["ma/x@1"], "the following list was absorbed");

        let wrong = parse_resolution("---\nevolution: e\nindependence: independent\n---\n");
        assert_eq!(wrong.independence, "independent");

        let absent = parse_resolution("---\nevolution: e\ntips:\n  - ma/x@1\n---\n");
        assert_eq!(absent.independence, "");
    }

    /// `independence:` between a list and its items must not swallow the items.
    ///
    /// It is a scalar key, so it ends whatever list preceded it — the same rule `date:`
    /// follows. A parser that forgot to reset would file `- ma/b@2` under `synthesized_by`.
    #[test]
    fn independence_ends_the_list_above_it() {
        let head = parse_resolution(
            "---\ntips:\n  - ma/a@1\nindependence: distinct-seats\nsynthesized-by: ma/a\n---\n",
        );
        assert_eq!(head.tips, ["ma/a@1"]);
        assert_eq!(head.independence, "distinct-seats");
        assert_eq!(head.synthesized_by, ["ma/a"]);
    }

    /// `rounds:` and `positions:` in the order PROTOCOL.md's record format writes them: the
    /// scalar sits between `synthesized-by` and `tips`, and the list comes last. A parser that
    /// did not end `tips` at `positions:` would file the positions as tips read.
    #[test]
    fn rounds_and_positions_are_read_in_the_protocol_order() {
        let head = parse_resolution(
            "---\nevolution: e\nsynthesized-by: ma/a\nrounds: 2\nindependence: distinct-seats\n\
             tips:\n  - ma/a@1\n  - ma/b@2\npositions:\n  - positions/a-e.md\n  - positions/b-e.md\n---\n",
        );
        assert_eq!(head.rounds, "2");
        assert_eq!(head.tips, ["ma/a@1", "ma/b@2"]);
        assert_eq!(head.positions, ["positions/a-e.md", "positions/b-e.md"]);
        assert_eq!(head.synthesized_by, ["ma/a"]);
    }

    /// A count that is not one is kept as written, so the check can say *malformed* rather
    /// than *missing*. And a record written before the fields existed carries neither.
    #[test]
    fn rounds_is_read_verbatim_and_positions_as_a_scalar_too() {
        let head = parse_resolution("---\nrounds: two\npositions: positions/a-e.md\n---\n");
        assert_eq!(head.rounds, "two");
        assert_eq!(head.positions, ["positions/a-e.md"]);

        let absent = parse_resolution("---\nevolution: e\ntips:\n  - ma/x@1\n---\n");
        assert_eq!(absent.rounds, "");
        assert!(absent.positions.is_empty(), "{absent:?}");
    }

    /// A record with no frontmatter costs its fields and nothing else.
    #[test]
    fn a_record_without_frontmatter_still_reports() {
        let head = parse_resolution("# Just prose\n");
        assert_eq!(head, RecordHead::default());
    }

    #[test]
    fn a_key_after_tips_ends_the_list() {
        let text = "---\ntips:\n  - ma/a@1\ndate: 2026-01-01\n---\n";
        let head = parse_resolution(text);
        assert_eq!(head.tips, ["ma/a@1"]);
        assert_eq!(head.date, "2026-01-01");
    }

    #[test]
    fn a_repository_with_no_electors_says_so() {
        let r = SanghaReport {
            collective: false,
            electors: vec![],
            positions: vec![],
            resolutions: vec![],
            unread: None,
        };
        assert!(render_sangha(&r).contains("not in collective mode"));
    }
}

/// `yidam sangha`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct SanghaArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl SanghaArgs {
    /// Run `yidam sangha` as these arguments ask.
    pub fn run(self) -> Result<()> {
        sangha(self.root.as_deref(), self.format.value)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::SanghaArgs;

    #[derive(Parser)]
    struct SanghaArgsHarness {
        #[command(flatten)]
        args: SanghaArgs,
    }

    fn sangha_args(argv: &[&str]) -> Result<SanghaArgs, clap::Error> {
        SanghaArgsHarness::try_parse_from(std::iter::once("sangha").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn sangha_declares_root_and_the_shared_format() {
        assert_eq!(
            crate::cmd::args::declared::<SanghaArgsHarness>(),
            [
                crate::cmd::args::ROOT_DECLARED,
                crate::cmd::args::FORMAT_DECLARED
            ]
        );
    }

    #[test]
    fn sangha_bare_reads_here_as_text() {
        let a = sangha_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn sangha_flags_land_in_their_own_fields() {
        let a = sangha_args(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn sangha_refuses_a_format_it_does_not_have() {
        let e = sangha_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
