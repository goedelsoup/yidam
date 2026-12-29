//! The orphan clock tracks incoming counts and moves without retaining parsed nodes.
//! Path IDs cover every revision so a link can precede the arrival of its target.

use super::{change_stream, is_class, is_instance, moved_from, stream_batch, Age};
use anyhow::{bail, Result};
use std::collections::HashMap;
use std::path::Path;

#[derive(Default)]
struct Node {
    // None means absent. A present node with no edges still has an age.
    targets: Option<Vec<usize>>,
    incoming: usize,
    since: Option<usize>,
    departed: Option<usize>,
}

/// Like the general replay, count class-only frames and require git to supply
/// every requested object. Discard each blob as soon as its edges are known.
pub(crate) fn uncited_age_over(root: &Path) -> Result<HashMap<String, Age>> {
    let mut commits = change_stream(root)?;
    for c in &mut commits {
        c.changes
            .retain(|ch| is_instance(&ch.path) || is_class(&ch.path));
    }
    commits.retain(|c| !c.changes.is_empty());
    let mut ids = HashMap::new();
    let mut requests = Vec::new();
    for ch in commits.iter().flat_map(|c| &c.changes) {
        if is_instance(&ch.path) {
            let id = ids.len();
            ids.entry(ch.path.as_str()).or_insert(id);
        }
        if ch.status != b'D' {
            requests.push(ch.blob.clone());
        }
    }
    let mut nodes: Vec<Node> = (0..ids.len()).map(|_| Node::default()).collect();
    let mut missing = None;
    stream_batch(root, requests, |objects| {
        let mut affected = Vec::new();
        let mut moves = Vec::new();
        for (frame, commit) in commits.iter().enumerate() {
            for ch in &commit.changes {
                let deleted = ch.status == b'D';
                let text = if deleted {
                    None
                } else {
                    match objects.next() {
                        Some(Some((_, text))) => text,
                        Some(None) => {
                            missing.get_or_insert(&ch.blob);
                            continue;
                        }
                        None => return, // stream_batch reports the short read
                    }
                };
                let Some(&id) = ids.get(ch.path.as_str()) else {
                    continue;
                };
                let old = nodes[id].targets.take();
                let arriving = old.is_none();
                for target in old.into_iter().flatten() {
                    nodes[target].incoming -= 1;
                    affected.push(target);
                }
                if deleted {
                    if let Some(start) = nodes[id].since.take() {
                        nodes[id].departed = Some(start);
                    }
                    continue;
                }
                let inst = crate::parse::parse_instance(text.as_deref().unwrap_or_default());
                if arriving {
                    if let Some(from) =
                        moved_from(&ch.path, &inst).and_then(|path| ids.get(path.as_str()).copied())
                    {
                        moves.push((from, id));
                    }
                }
                let mut targets: Vec<_> = inst
                    .links
                    .iter()
                    .flatten()
                    .filter_map(|link| {
                        let path =
                            super::resolve_target(Path::new(&ch.path), link.target.as_deref()?);
                        ids.get(crate::paths::slash(&path).as_str()).copied()
                    })
                    .collect();
                targets.sort_unstable();
                targets.dedup();
                for &target in &targets {
                    nodes[target].incoming += 1;
                    affected.push(target);
                }
                nodes[id].targets = Some(targets);
                affected.push(id);
            }
            // Only the final tree decides whether this was a move or a copy.
            for (from, to) in moves.drain(..) {
                if nodes[from].targets.is_none() {
                    nodes[to].since = nodes[from].departed.take();
                }
            }
            // A citation replaced in this commit never lapsed. Recheck only
            // changed nodes and the targets of their old and new links.
            for id in affected.drain(..) {
                let node = &mut nodes[id];
                if node.targets.is_some() && node.incoming == 0 {
                    node.since.get_or_insert(frame);
                } else {
                    node.since = None;
                }
            }
        }
    })?;
    if let Some(id) = missing {
        bail!("`git cat-file` failed: the object {id} is missing or unreadable");
    }
    Ok(ids
        .into_iter()
        .filter_map(|(path, id)| {
            let first = nodes[id].since?;
            let c = &commits[first];
            Some((
                path.to_owned(),
                Age {
                    sha: c.sha.clone(),
                    ts: c.ts,
                    commits: commits.len() - first,
                },
            ))
        })
        .collect())
}
