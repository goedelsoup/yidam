use anyhow::Result;
use std::collections::HashSet;
use std::path::Path;

use crate::parse::{CorpusInstance, CorpusLink};

#[derive(serde::Serialize)]
struct NodeChange {
    node: String,
    /// `added` | `removed` | `modified`.
    status: &'static str,
    label: String,
    /// Claims added, removed or retagged, paired by their text (#2379). A reworded claim
    /// counts twice. Zero for an added or removed node.
    claims_changed: usize,
}

#[derive(serde::Serialize)]
struct EdgeChange {
    /// `added` | `removed`.
    status: &'static str,
    from: String,
    relationship: String,
    to: String,
}

#[derive(serde::Serialize)]
struct DiffReport {
    range: String,
    nodes: Vec<NodeChange>,
    edges: Vec<EdgeChange>,
}

fn edge_change(status: &'static str, source: &str, link: &CorpusLink) -> EdgeChange {
    EdgeChange {
        status,
        from: source.to_string(),
        relationship: link
            .relationship
            .clone()
            .unwrap_or_else(|| "link".to_string()),
        to: link.target.clone().unwrap_or_else(|| "?".to_string()),
    }
}

pub fn diff_corpus(
    root: Option<&std::path::Path>,
    range: &str,
    format: crate::report::Format,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let (before_ref, after_ref) = parse_range(range);

    // Normalise to an explicit two-dot range so git diff is unambiguous
    let git_range = format!("{before_ref}..{after_ref}");

    // The range is half command-line input, so it goes behind `--end-of-options`; the
    // pathspec goes behind `--`. Both separators are the runner's, so neither can be
    // forgotten here. `core.quotepath=false` is the runner's too — without it a node named
    // `café.yml` reached the parser below escaped, matched no prefix, and was dropped.
    //
    // `--no-renames` because git pairs a moved file into one `R<score>` line carrying two
    // paths, which no arm below reads, and a moved node vanished from the report (#2337).
    // Path is a node's identity, so a move is a removal and an addition. It also overrides a
    // `diff.renames = copies` in the user's config, which would send `C<score>` lines.
    let diff_text = crate::git::Git::new(&root)
        .args(["diff", "--name-status", "--no-renames"])
        .rev(&git_range)
        .paths([".yidam/corpus/"])
        .run()?;

    let mut node_lines: Vec<String> = Vec::new();
    let mut edge_lines: Vec<String> = Vec::new();
    // Accumulated in the same arms as the display lines, so the two renderings cannot
    // disagree about what changed.
    let mut nodes: Vec<NodeChange> = Vec::new();
    let mut edges: Vec<EdgeChange> = Vec::new();

    for line in diff_text.lines() {
        let Some((status, raw_path)) = line.split_once('\t') else {
            continue;
        };
        let path = Path::new(raw_path);

        // Skip ontology schema files; only handle instance .yml files
        if raw_path.ends_with(".ont.yml") || !raw_path.ends_with(".yml") {
            continue;
        }
        if !raw_path.contains(".yidam/corpus/") {
            continue;
        }

        // Display path strips the leading `.yidam/` for brevity
        let display = raw_path.strip_prefix(".yidam/").unwrap_or(raw_path);

        match status {
            "A" => {
                let new_yaml = git_show(&root, &after_ref, path).unwrap_or_default();
                let inst = parse_inst(&new_yaml);
                let label = inst_label(&inst, path);
                node_lines.push(format!("+ node  {display:<55} [added]"));
                nodes.push(NodeChange {
                    node: display.to_string(),
                    status: "added",
                    label: label.clone(),
                    claims_changed: 0,
                });
                for link in inst.links.unwrap_or_default() {
                    edges.push(edge_change("added", &label, &link));
                    edge_lines.push(edge_line('+', &label, &link, "added"));
                }
            }
            "D" => {
                let old_yaml = git_show(&root, &before_ref, path).unwrap_or_default();
                let inst = parse_inst(&old_yaml);
                let label = inst_label(&inst, path);
                node_lines.push(format!("- node  {display:<55} [removed]"));
                nodes.push(NodeChange {
                    node: display.to_string(),
                    status: "removed",
                    label: label.clone(),
                    claims_changed: 0,
                });
                for link in inst.links.unwrap_or_default() {
                    edges.push(edge_change("removed", &label, &link));
                    edge_lines.push(edge_line('-', &label, &link, "removed"));
                }
            }
            // A type change (`T`, a file become a symlink) is still that node, changed.
            "M" | "T" => {
                let old_yaml = git_show(&root, &before_ref, path).unwrap_or_default();
                let new_yaml = git_show(&root, &after_ref, path).unwrap_or_default();
                let old_inst = parse_inst(&old_yaml);
                let new_inst = parse_inst(&new_yaml);
                let label = inst_label(&new_inst, path);

                let old_fields = claim_fields_at(&root, &before_ref, &old_inst, path);
                let new_fields = claim_fields_at(&root, &after_ref, &new_inst, path);
                let claim_delta =
                    count_claim_changes(&old_yaml, &old_fields, &new_yaml, &new_fields);
                let note = if claim_delta == 0 {
                    "modified".to_string()
                } else if claim_delta == 1 {
                    "modified — 1 claim changed".to_string()
                } else {
                    format!("modified — {claim_delta} claims changed")
                };
                node_lines.push(format!("~ node  {display:<55} [{note}]"));
                nodes.push(NodeChange {
                    node: display.to_string(),
                    status: "modified",
                    label: label.clone(),
                    claims_changed: claim_delta,
                });

                let old_links: HashSet<String> = old_inst
                    .links
                    .unwrap_or_default()
                    .iter()
                    .map(link_key)
                    .collect();
                let new_links_vec = new_inst.links.unwrap_or_default();
                let new_link_keys: HashSet<String> = new_links_vec.iter().map(link_key).collect();

                for link in &new_links_vec {
                    if !old_links.contains(&link_key(link)) {
                        edges.push(edge_change("added", &label, link));
                        edge_lines.push(edge_line('+', &label, link, "added"));
                    }
                }
                // Re-parse old links to report removals
                let old_inst2 = parse_inst(&old_yaml);
                for link in old_inst2.links.unwrap_or_default() {
                    if !new_link_keys.contains(&link_key(&link)) {
                        edges.push(edge_change("removed", &label, &link));
                        edge_lines.push(edge_line('-', &label, &link, "removed"));
                    }
                }
            }
            // A letter with no arm is a change this report would leave out while saying it
            // had listed them all, which is what `R` did before `--no-renames` (#2337).
            other => anyhow::bail!(
                "git diff reported status `{other}` for {display}, which yidam diff cannot read"
            ),
        }
    }

    if format.is_json() {
        return crate::report::emit(
            &root,
            DiffReport {
                range: range.to_string(),
                nodes,
                edges,
            },
        );
    }

    if node_lines.is_empty() && edge_lines.is_empty() {
        println!("No corpus instance changes in {range}.");
        return Ok(());
    }

    for line in &node_lines {
        println!("{line}");
    }
    if !edge_lines.is_empty() {
        if !node_lines.is_empty() {
            println!();
        }
        for line in &edge_lines {
            println!("{line}");
        }
    }

    Ok(())
}

// ── helpers ───────────────────────────────────────────────────────────────────

pub(crate) fn parse_range(range: &str) -> (String, String) {
    if let Some(idx) = range.find("..") {
        let before = range[..idx].to_string();
        let after = range[idx + 2..].to_string();
        (
            before,
            if after.is_empty() {
                "HEAD".to_string()
            } else {
                after
            },
        )
    } else {
        (range.to_string(), "HEAD".to_string())
    }
}

fn git_show(root: &Path, git_ref: &str, path: &Path) -> Option<String> {
    let spec = format!("{git_ref}:{}", path.display());
    // `.output()`, not `.run()`: this is file content, and a trimmed file is not the file.
    let out = crate::git::Git::new(root)
        .arg("show")
        .rev(&spec)
        .output()
        .ok()?;
    if out.status.success() {
        String::from_utf8(out.stdout).ok()
    } else {
        None
    }
}

/// One instance out of one blob, for a revision that is not checked out.
///
/// **Not a duplicate of [`crate::corpus`]'s read** (#1116). What it reads is a `git show` of
/// a past revision, where the corpus model's loaders read paths on disk. `query::at` does
/// reconstruct a corpus from blobs, so the bar is not that the model cannot see history — it
/// is that this wants one deserialized instance and `at` wants a whole commit's corpus,
/// resolved edges and ontology included, at the cost of a tree listing and a blob fill.
///
/// The record is the model's: [`crate::corpus::parse_or_default`] is the one place bytes
/// become a [`CorpusInstance`], so a revision that does not parse degrades here exactly as
/// it would under the gate. The outcome is dropped because `diff` reports what changed
/// between two revisions and has no place to say a side was unreadable — a limitation, and
/// the honest description of it is that an unparseable past revision reads as an empty node.
fn parse_inst(yaml: &str) -> CorpusInstance {
    crate::corpus::parse_or_default(yaml).0
}

fn inst_label(inst: &CorpusInstance, path: &Path) -> String {
    inst.label.clone().unwrap_or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("?")
            .to_string()
    })
}

fn link_key(link: &CorpusLink) -> String {
    format!(
        "{}|{}",
        link.target.as_deref().unwrap_or(""),
        link.relationship.as_deref().unwrap_or("")
    )
}

fn target_display(target: &str) -> &str {
    // "../concept/formation.yml" → "formation"
    // Falls back to the full target string if parsing fails
    Path::new(target)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(target)
}

fn edge_line(sigil: char, source: &str, link: &CorpusLink, tag: &str) -> String {
    let target = link.target.as_deref().unwrap_or("?");
    let rel = link.relationship.as_deref().unwrap_or("link");
    let dst = target_display(target);
    format!("{sigil} edge  {source} →[{rel}]→ {dst:<40}  [{tag}]")
}

/// The claim fields the node's class declared at `git_ref`, read from that revision's
/// `<class>.ont.yml`.
///
/// The class is the node's declared `class:`, then its directory, as `lint history` resolves
/// it (`read_open`). Each side reads its own revision's ontology, so a class that declared a
/// `type: claim` property between the two refs is read as each side declared it. A class file
/// that is absent at that ref declares nothing, the degrade [`parse_inst`] already documents.
fn claim_fields_at(root: &Path, git_ref: &str, inst: &CorpusInstance, path: &Path) -> Vec<String> {
    let class = inst
        .class
        .clone()
        .unwrap_or_else(|| crate::paths::class_of_path(path));
    let rel = format!(".yidam/corpus/{class}.ont.yml");
    let Some(text) = git_show(root, git_ref, Path::new(&rel)) else {
        return Vec::new();
    };
    let parsed = crate::corpus::Class::parse(rel, text);
    crate::claims::ClaimFields::from_classes([&parsed])
        .for_class(&class)
        .to_vec()
}

/// How many claims were added, removed or retagged between two revisions of one node (#2379).
///
/// Both sides are read by [`crate::claims::claims_in_node`], the reader `status`, `claims` and
/// the agent surface share. It masks the `links:` block, whose `claim_tag`s are the edges'
/// claims, and the `yidam:` block, whose finding records name tags in the gate's sentences
/// (#2374). It also reads scoped tags, and it does not count a tag that is named rather than
/// made or one inside a fenced block.
///
/// Claims are paired by where they sit and their text; what is compared is the tag: standing,
/// qualifier and unanswerable reason. A retag is one change. A claim reworded is one claim gone
/// and one come, so it is two: the text is the claim's identity, and nothing else pairs them.
fn count_claim_changes(
    old: &str,
    old_fields: &[String],
    new: &str,
    new_fields: &[String],
) -> usize {
    use crate::claims::{ClaimScope, ServedClaim};
    use std::collections::BTreeMap;

    type Key = (ClaimScope, Option<String>, String);
    type Tag = (&'static str, Option<String>, Option<&'static str>);

    fn by_text(claims: Vec<ServedClaim>) -> BTreeMap<Key, Vec<Tag>> {
        let mut out: BTreeMap<Key, Vec<Tag>> = BTreeMap::new();
        for c in claims {
            out.entry((c.scope, c.property, c.text)).or_default().push((
                c.standing,
                c.qualifier,
                c.unanswerable,
            ));
        }
        out
    }

    let old = by_text(crate::claims::claims_in_node(old, old_fields));
    let mut new = by_text(crate::claims::claims_in_node(new, new_fields));
    let mut changed = 0;
    for (key, before) in old {
        let after = new.remove(&key).unwrap_or_default();
        // The tags both sides hold are the claims that did not change; of the rest, a pair of
        // one gone and one come is a retag and counts once.
        let mut unmatched = after.clone();
        let mut kept = 0;
        for tag in &before {
            if let Some(i) = unmatched.iter().position(|t| t == tag) {
                unmatched.swap_remove(i);
                kept += 1;
            }
        }
        changed += before.len().max(after.len()) - kept;
    }
    changed + new.values().map(Vec::len).sum::<usize>()
}

/// `yidam diff`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct DiffArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Git range, e.g. `main..HEAD`, `HEAD~5`, `abc123..def456`
    range: String,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl DiffArgs {
    /// Run `yidam diff` as these arguments ask.
    pub fn run(self) -> Result<()> {
        diff_corpus(self.root.as_deref(), &self.range, self.format.value)
    }
}

#[cfg(test)]
mod args_tests {
    use super::DiffArgs;
    use clap::Parser;
    use std::path::Path;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: DiffArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<DiffArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("diff").chain(argv.iter().copied())).map(|h| h.args)
    }

    #[test]
    fn a_bare_range_is_diffed_here_as_text() {
        let a = try_parse(&["main..HEAD"]).unwrap();
        assert_eq!(a.range, "main..HEAD");
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn each_flag_lands_in_its_own_field() {
        let a = try_parse(&["--format", "json", "HEAD~5", "--root", "there"]).unwrap();
        assert_eq!(a.range, "HEAD~5");
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn a_diff_with_no_range_is_refused() {
        let e = try_parse(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }
}

/// A finding record is not a claim the node made (#2374), beside the readers of #2360 in
/// `cmd/lint/records_are_not_prose.rs`.
#[cfg(test)]
mod record_tests {
    use super::count_claim_changes;
    use crate::findings::fixture::{carrying, LOADED};

    const NODE: &str = "class: concept\nlabel: Canyon\ndescription: |\n  It measures flow. [inference]\nlinks:\n  - target: ../concept.ont.yml\n    relationship: instance-of\n";

    /// The sentence `local-citation-tag-drift` writes, which `propose` records as it stands.
    const GATE: &str = "cites `observation/example` at [verified] and this corpus holds that span at [open] — the citation is a claim about a node in the same tree";

    fn changes(old: &str, new: &str) -> usize {
        count_claim_changes(old, &[], new, &[])
    }

    #[test]
    fn opening_or_closing_a_record_changes_no_claim() {
        for detail in [LOADED, GATE] {
            let carried = carrying(NODE, detail);
            assert_eq!(changes(NODE, &carried), 0, "{detail:?}");
            assert_eq!(changes(&carried, NODE), 0, "{detail:?}");
        }
    }

    /// The node's own claim is counted as it was with a record beside it, on either side.
    #[test]
    fn a_claim_changed_beside_a_record_counts_as_it_did() {
        let retagged = NODE.replace("[inference]", "[verified]");
        assert_eq!(changes(NODE, &retagged), 1);
        assert_eq!(
            changes(&carrying(NODE, LOADED), &carrying(&retagged, LOADED)),
            1
        );
        assert_eq!(changes(NODE, &carrying(&retagged, LOADED)), 1);
    }
}

/// `claims_changed` counts the claims the shared reader serves, paired by text (#2379).
#[cfg(test)]
mod claim_tests {
    use super::count_claim_changes;

    /// A node whose description holds `prose`, with one link.
    fn node(prose: &str) -> String {
        format!(
            "class: concept\nlabel: Canyon\ndescription: |\n  {prose}\nlinks:\n  - target: ../concept.ont.yml\n    relationship: instance-of\n"
        )
    }

    fn changes(old: &str, new: &str) -> usize {
        count_claim_changes(old, &[], new, &[])
    }

    const BASE: &str = "It measures flow. [inference]";

    #[test]
    fn a_retag_is_one_change() {
        let from = node(BASE);
        let to = node("It measures flow. [verified]");
        assert_eq!(changes(&from, &to), 1);
        assert_eq!(changes(&to, &from), 1);
    }

    #[test]
    fn a_scoped_tag_gained_or_changed_is_one_change() {
        let open = node("Flow is gauged. [open]");
        let superseded = node("Flow is gauged. [open — unanswerable: superseded]");
        assert_eq!(changes(&open, &superseded), 1);

        let bare = node("Flow is gauged. [verified]");
        let cited = node("Flow is gauged. [verified — Pearl 2009]");
        assert_eq!(changes(&bare, &cited), 1);
    }

    #[test]
    fn an_edge_claim_tag_is_not_the_nodes_claim() {
        let plain = node(BASE);
        let tagged = format!("{plain}    claim_tag: \"[open]\"\n");
        assert_eq!(changes(&plain, &tagged), 0);
    }

    #[test]
    fn a_named_tag_or_one_in_a_fence_is_no_claim() {
        let plain = node(BASE);
        for prose in [
            "It measures flow. [inference] This claim is not `[verified]`.",
            "It measures flow. [inference]\n  ```\n  Flow is gauged. [open]\n  ```",
        ] {
            assert_eq!(changes(&plain, &node(prose)), 0, "{prose:?}");
        }
    }

    #[test]
    fn a_claim_added_or_removed_is_one_change() {
        let one = node(BASE);
        let two = node("It measures flow. [inference] It reports daily. [verified]");
        assert_eq!(changes(&one, &two), 1);
        assert_eq!(changes(&two, &one), 1);
    }

    #[test]
    fn a_sentence_written_twice_is_two_claims() {
        let one = node(BASE);
        let twice = node("It measures flow. [inference] It measures flow. [inference]");
        assert_eq!(changes(&one, &twice), 1);
    }

    #[test]
    fn a_reworded_claim_is_one_gone_and_one_come() {
        let from = node(BASE);
        let to = node("It gauges flow. [inference]");
        assert_eq!(changes(&from, &to), 2);
    }

    #[test]
    fn a_declared_claim_property_retagged_is_one_change() {
        let fields = ["claim_tag".to_string()];
        let at =
            |tag: &str| format!("class: lead\nlabel: A lead\nproperties:\n  claim_tag: {tag}\n");
        assert_eq!(
            count_claim_changes(&at("open"), &fields, &at("verified"), &fields),
            1
        );
        assert_eq!(
            count_claim_changes(&at("open"), &fields, &at("open"), &fields),
            0
        );
    }
}
