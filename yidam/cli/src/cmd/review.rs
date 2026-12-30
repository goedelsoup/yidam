//! A declaration's review state, read from git history (RFC-0078).
//!
//! Each declaration in a class file — the class's own `label` and `description`, each
//! `properties:` entry, each `edges:` entry — has a *writer*: the commit that introduced its
//! present content. The writer is found by walking git's simplified history of the one file
//! (`rev-list --parents HEAD -- <file>`), passing the declaration to the first rewritten
//! parent that holds it with the same key and equal content. The writer's author, trailers and
//! signature then give one of three words: [`ReviewState::Drafted`], [`ReviewState::Attested`]
//! or [`ReviewState::Unattested`]. Beside it, [`Review::agents`] holds the co-author lines of
//! that commit that name an agent (§8). The two are separate facts, and neither is a review.
//!
//! Nothing here is stored. The answer is recomputed from history on every read, so no commit
//! can set it by editing a file. Where history cannot answer, the review is absent: the corpus
//! is not in a repository, the clone is shallow, the declaration differs from `HEAD`'s or the
//! file is untracked, or two entries share the declaration's key.
//!
//! **Cost.** One `rev-list` per class file, one `cat-file --batch` for every revision of every
//! class file, one `log` over the writer commits, and a second `log` over the commits that
//! verify as good only when `electors.md` binds a key. Never a process per declaration.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use yidam_core::yaml::Value;

use crate::cmd::lint::unread::{asked, said};
use crate::corpus::Class;

/// The three words a writer commit reads as. Serialized lowercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReviewState {
    /// A yidam tool authored the writer: its author email's domain is `yidam`, or its message
    /// carries a `Proposed-from:` trailer. Wins over any signature.
    Drafted,
    /// The writer is signed by a key the reading clone trusts (`%G?` is `G` under its own
    /// configuration) and that no `electors.md` seat binds.
    Attested,
    /// Neither.
    Unattested,
}

/// The addresses an agent harness writes in a `Co-Authored-By:` trailer (RFC-0078 §8).
///
/// The one copy in the code. The gate `agent_addresses` holds `docs/configuration.md`'s table to
/// it, and every example co-author line the prelude, the scaffold and the plugin show. An address
/// joins when a real commit or the vendor's documentation shows it, never by guess.
const AGENT_ADDRESSES: &[&str] = &["noreply@anthropic.com", "noreply@openai.com"];

/// A declaration's review: the word, and the commit that wrote its present content.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Review {
    pub state: ReviewState,
    /// The writer's full object name. Never abbreviated: an abbreviation's length varies by
    /// clone.
    pub commit: String,
    /// The writer's `Co-Authored-By:` values that name an agent, as written and in order
    /// (RFC-0078 §8). Omitted when there are none, which means unknown and not "a person".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

/// An edge declaration's key: `relationship`, `target` and `direction`, an absent one read as
/// the empty string (RFC-0078 §1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct EdgeKey {
    relationship: String,
    target: String,
    direction: String,
}

/// What a declaration is keyed by within its file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum DeclKey {
    /// The class itself: its `label` and `description`, as a pair.
    Class,
    /// A property, by `name`.
    Property(String),
    /// An edge, by relationship, target and direction.
    Edge(EdgeKey),
}

/// One revision of a class file, reduced to its declarations and their content.
///
/// A key two entries share is left out, so it is neither reported nor passed through: it has
/// no single history.
type Decls = HashMap<DeclKey, Value>;

/// The review of every declaration of one class file that history can speak for.
#[derive(Debug, Default, Clone)]
pub(crate) struct ClassReview {
    class: Option<Review>,
    properties: HashMap<String, Review>,
    edges: HashMap<EdgeKey, Review>,
}

impl ClassReview {
    /// The class's own review, which speaks for its `label` and `description` only.
    pub(crate) fn class(&self) -> Option<&Review> {
        self.class.as_ref()
    }

    /// The review of the property named `name`.
    pub(crate) fn property(&self, name: &str) -> Option<&Review> {
        self.properties.get(name)
    }

    /// The review of one edge, by its key. An absent `direction` is `None` or `""` alike.
    pub(crate) fn edge(
        &self,
        relationship: &str,
        target: &str,
        direction: Option<&str>,
    ) -> Option<&Review> {
        self.edges.get(&EdgeKey {
            relationship: relationship.to_string(),
            target: target.to_string(),
            direction: direction.unwrap_or_default().to_string(),
        })
    }
}

/// The review of every class in a corpus, keyed by class name (the file stem).
#[derive(Debug, Default, Clone)]
pub(crate) struct Reviews {
    by_class: HashMap<String, ClassReview>,
    /// Why git could not read the history the reviews come from (#3138). There are none then,
    /// as in a thin clone: with one revision lost, a later commit reads as the writer of what
    /// that revision held.
    unread: Option<String>,
}

impl Reviews {
    fn unread(why: impl Into<String>) -> Self {
        Self {
            by_class: HashMap::new(),
            unread: Some(crate::yaml_text::one_line(&why.into())),
        }
    }

    /// These reviews, after saying on stderr that there are none because git failed.
    pub(crate) fn warned(self) -> Self {
        if let Some(why) = &self.unread {
            crate::stderr::log_line!(
                "warning: git could not be asked who wrote the ontology, so no declaration has a \
                 `review`: {why}"
            );
        }
        self
    }

    /// The reviews of one class's declarations. `None` when history speaks for none of them.
    pub(crate) fn of(&self, class: &str) -> Option<&ClassReview> {
        self.by_class.get(class)
    }
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the graph report step of RFC-0078")
)]
/// Every class file under `root`'s corpus, as it stands on disk, and its reviews.
pub(crate) fn read(root: &Path) -> Reviews {
    let corpus = crate::paths::yidam_corpus_dir(root);
    reviews(root, &crate::corpus::read_classes(&corpus))
}

/// The reviews of `classes`, whose [`Class::text`] is what the caller reads now.
///
/// Taken as parsed classes rather than read off disk so a caller holding an overlay — an
/// editor buffer that is not yet saved — is answered about the bytes it shows. Those differ
/// from `HEAD`'s, so no commit wrote them, and their declarations read as absent.
///
/// `root` is the repository root a corpus sits under; each class's file is
/// `.yidam/corpus/<name>.ont.yml` beneath it.
pub(crate) fn reviews(root: &Path, classes: &[Class]) -> Reviews {
    let mut out = Reviews::default();
    // Not in a repository: no history to speak. The prefix is the corpus root's place in the
    // repository, empty at its top; git paths are named from the top, so it is kept. A
    // repository with no commit passes here, and its `rev-list HEAD` below lists nothing.
    let Some(prefix) = crate::git::Git::new(root)
        .args(["rev-parse", "--show-prefix"])
        // `.lines()`, not `.try_run()`: a directory name may start with a space.
        .lines()
    else {
        let head = crate::git::names_commit(root, "HEAD").map_err(|why| said("rev-parse", &why));
        return match asked(root, head) {
            Ok(_) => out,
            Err(why) => Reviews::unread(why.to_string()),
        };
    };
    let prefix = prefix.into_iter().next().unwrap_or_default();
    // A shallow or partial clone would name the wrong commit as the writer of everything.
    if !crate::git::history_is_whole(root) {
        return out;
    }

    // Each class file's simplified history: one `rev-list` per file.
    let mut histories: Vec<(&Class, History)> = Vec::new();
    for class in classes {
        let rel = format!(".yidam/corpus/{}.ont.yml", class.name);
        let read = crate::git::Git::new(root)
            .args(["rev-list", "--parents", "--topo-order"])
            .rev("HEAD")
            .paths([&rel])
            .run()
            .map_err(|why| said("rev-list", &why));
        let listed = match asked(root, read) {
            Ok(listed) => listed,
            Err(why) => return Reviews::unread(why.to_string()),
        };
        let mut order: Vec<String> = Vec::new();
        let mut parents: HashMap<String, Vec<String>> = HashMap::new();
        for line in listed.lines() {
            let mut f = line.split_whitespace().map(str::to_string);
            let Some(sha) = f.next() else {
                continue;
            };
            parents.insert(sha.clone(), f.collect());
            order.push(sha);
        }
        // `--topo-order` shows no parent before its children, so the first commit listed is
        // the tip: the one whose file is `HEAD`'s.
        let Some(tip) = order.first().cloned() else {
            // Untracked: no commit ever held this file.
            continue;
        };
        histories.push((
            class,
            History {
                path: format!("{prefix}{rel}"),
                tip,
                order,
                parents,
                decls: HashMap::new(),
            },
        ));
    }

    // Every revision of every class file, in one `cat-file --batch`. A revision where the file
    // is absent (a deletion listed in its history) comes back missing, and holds nothing.
    let specs: Vec<String> = histories
        .iter()
        .flat_map(|(_, h)| h.order.iter().map(|c| format!("{c}:{}", h.path)))
        .collect();
    let blobs = match super::lint::history::files_at(root, &specs) {
        Ok(blobs) => blobs,
        Err(why) => return Reviews::unread(why.to_string()),
    };
    for (_, h) in &mut histories {
        for c in &h.order {
            let text = blobs.get(&format!("{c}:{}", h.path));
            let decls = text
                .and_then(|t| declarations(&h.path, t))
                .unwrap_or_default();
            h.decls.insert(c.clone(), decls);
        }
    }

    // Each declaration's writer.
    let mut writers: Vec<(String, DeclKey, String)> = Vec::new();
    for (class, h) in &histories {
        // A working tree that does not parse holds no declarations, so none is reported.
        let Some(now) = declarations(&class.rel, &class.text) else {
            continue;
        };
        let Some(head) = h.decls.get(&h.tip) else {
            continue;
        };
        for (key, value) in &now {
            // Bytes no commit wrote: an uncommitted edit, or a file deleted at `HEAD`.
            if head.get(key) != Some(value) {
                continue;
            }
            writers.push((class.name.clone(), key.clone(), h.writer(key, value)));
        }
    }

    let unique: Vec<&str> = {
        let mut seen = HashSet::new();
        writers
            .iter()
            .map(|(_, _, c)| c.as_str())
            .filter(|c| seen.insert(*c))
            .collect()
    };
    let states = match states(root, &unique) {
        Some(states) => states,
        None => return Reviews::unread("`git log` failed on the commits that wrote it"),
    };

    for (class, key, commit) in writers {
        // A writer `git log` could not describe is a writer history does not speak for.
        let Some((state, agents)) = states.get(&commit).cloned() else {
            continue;
        };
        let review = Review {
            state,
            commit,
            agents,
        };
        let entry = out.by_class.entry(class).or_default();
        match key {
            DeclKey::Class => entry.class = Some(review),
            DeclKey::Property(name) => {
                entry.properties.insert(name, review);
            }
            DeclKey::Edge(edge) => {
                entry.edges.insert(edge, review);
            }
        }
    }
    out
}

/// One class file's simplified history.
struct History {
    /// The path as git names it, from the top of the repository.
    path: String,
    /// The first commit listed, whose file is `HEAD`'s.
    tip: String,
    /// Every listed commit, tip first.
    order: Vec<String>,
    /// Each listed commit's parents, as `--parents` rewrites them, in parent order.
    parents: HashMap<String, Vec<String>>,
    /// Each listed commit's declarations.
    decls: HashMap<String, Decls>,
}

impl History {
    /// The commit that introduced `value` under `key` (RFC-0078 §2).
    ///
    /// From the tip, the declaration passes to the first parent that holds the same key with
    /// equal content. The commit no parent holds it for is the writer; a commit with no
    /// parent is the writer of whatever reaches it.
    fn writer(&self, key: &DeclKey, value: &Value) -> String {
        let mut at = &self.tip;
        loop {
            let next = self.parents.get(at).into_iter().flatten().find(|p| {
                self.decls
                    .get(p.as_str())
                    .and_then(|d| d.get(key))
                    .is_some_and(|v| v == value)
            });
            match next {
                Some(p) => at = p,
                None => return at.clone(),
            }
        }
    }
}

/// A class file's declarations, or `None` when the revision does not parse.
///
/// "Parses" is [`Class::parse`]'s one verdict, so a file `lint` reports as malformed holds no
/// declarations here either. Content is the parsed YAML value: comments, whitespace, key order
/// within an entry and the entry's place in its list do not count.
fn declarations(rel: &str, text: &str) -> Option<Decls> {
    let class = Class::parse(rel, text);
    if class.malformed.is_some() {
        return None;
    }
    let doc: Value = yidam_core::yaml::from_str(text).ok()?;
    let field = |name: &str| doc.get(name).cloned().unwrap_or(Value::Null);
    let entries = |name: &str| match doc.get(name) {
        Some(Value::Sequence(entries)) => entries.as_slice(),
        _ => &[],
    };

    let mut found: Vec<(DeclKey, Value)> = vec![(
        DeclKey::Class,
        Value::Sequence(vec![field("label"), field("description")]),
    )];
    // The key is the class reader's own reading of the entry, paired with it by position, so
    // a surface that holds a `Class` asks with the words this was filed under. A second
    // reading of the raw value would agree on every string and differ on what is not one:
    // `target: 0x10` is `0x10` to the reader and `16` to a YAML number (#2100).
    for (p, e) in class.properties.iter().zip(entries("properties")) {
        found.push((DeclKey::Property(p.name.clone()), e.clone()));
    }
    for (c, e) in class.edges.iter().zip(entries("edges")) {
        let key = EdgeKey {
            relationship: c.relationship.clone(),
            target: c.target.clone(),
            direction: c.direction.clone().unwrap_or_default(),
        };
        found.push((DeclKey::Edge(key), e.clone()));
    }

    let mut count: HashMap<&DeclKey, usize> = HashMap::new();
    for (k, _) in &found {
        *count.entry(k).or_default() += 1;
    }
    let shared: HashSet<DeclKey> = count
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(k, _)| k.clone())
        .collect();
    Some(
        found
            .into_iter()
            .filter(|(k, _)| !shared.contains(k))
            .collect(),
    )
}

/// What git says about one writer commit.
struct Writer {
    email: String,
    /// `%G?` under the clone's own configuration.
    verified: String,
    /// The `Proposed-from:` trailer values, as git reads trailers.
    proposed_from: String,
    /// The `Co-authored-by:` trailer values, one a line, as git reads trailers.
    co_authors: String,
}

/// Whether a co-author line names an agent: the address in its angle brackets is one of
/// [`AGENT_ADDRESSES`], in any case. The name is not read, since a person may be called Claude.
fn names_an_agent(co_author: &str) -> bool {
    co_author
        .rsplit_once('<')
        .and_then(|(_, rest)| rest.split_once('>'))
        .is_some_and(|(address, _)| {
            AGENT_ADDRESSES
                .iter()
                .any(|known| known.eq_ignore_ascii_case(address.trim()))
        })
}

impl Writer {
    /// RFC-0078 §3: the author email's domain is `yidam` exactly, or a `Proposed-from:`
    /// trailer is present.
    fn drafted(&self) -> bool {
        self.email
            .rsplit_once('@')
            .is_some_and(|(_, domain)| domain == "yidam")
            || !self.proposed_from.trim().is_empty()
    }

    /// RFC-0078 §8: every co-author line that names an agent, in the order of the message.
    fn agents(&self) -> Vec<String> {
        self.co_authors
            .lines()
            .filter(|line| names_an_agent(line))
            .map(str::to_string)
            .collect()
    }
}

/// Each writer commit's state and the agents it names: one `git log` over all of them, and a second over the ones that
/// verify as good when `electors.md` binds a key.
fn states(root: &Path, commits: &[&str]) -> Option<HashMap<String, (ReviewState, Vec<String>)>> {
    let mut out = HashMap::new();
    if commits.is_empty() {
        return Some(out);
    }
    // git reads the trailers, so what counts as the trailer block is git's rule and a co-author
    // line quoted in the body is text. The key matches in any case. `unfold` puts a value folded
    // over several lines on one, so a line here is one trailer.
    let text = log_no_walk(
        crate::git::Git::new(root),
        "%H%x00%ae%x00%G?%x00%(trailers:key=Proposed-from,valueonly)\
         %x00%(trailers:key=Co-authored-by,valueonly,unfold)",
        commits,
    )?;
    let mut writers: HashMap<String, Writer> = HashMap::new();
    for record in records(&text) {
        let f: Vec<&str> = record.split('\0').collect();
        let [sha, email, verified, proposed_from, co_authors] = f[..] else {
            continue;
        };
        writers.insert(
            sha.to_string(),
            Writer {
                email: email.to_string(),
                verified: verified.to_string(),
                proposed_from: proposed_from.to_string(),
                co_authors: co_authors.to_string(),
            },
        );
    }

    let good: Vec<&str> = writers
        .iter()
        .filter(|(_, w)| !w.drafted() && w.verified == "G")
        .map(|(sha, _)| sha.as_str())
        .collect();
    let seated = seat_signed(root, &good);

    for (sha, w) in &writers {
        let state = if w.drafted() {
            ReviewState::Drafted
        } else if w.verified == "G" && !seated.contains(sha.as_str()) {
            ReviewState::Attested
        } else {
            ReviewState::Unattested
        };
        out.insert(sha.clone(), (state, w.agents()));
    }
    Some(out)
}

/// Of `good` — commits that verify under the clone's own configuration — those a key some
/// `electors.md` seat binds signed (RFC-0078 §4).
///
/// Read under the allowed-signers file [`crate::cmd::lint::attest`] generates from the
/// registry, passed as `-c` for this one read. A commit counts as a seat's when it verifies
/// there **and** names a seat's principal: an OpenPGP signature reads `G` under any SSH
/// allowed-signers file, since that file plays no part in checking it, and is a person's.
///
/// When the check cannot be run — the file cannot be written, or git refuses — every commit
/// is counted as a seat's, so the failure reads toward `unattested` rather than away from it.
fn seat_signed(root: &Path, good: &[&str]) -> HashSet<String> {
    if good.is_empty() {
        return HashSet::new();
    }
    let electors =
        std::fs::read_to_string(crate::paths::yidam_sangha_dir(root).join("electors.md"))
            .unwrap_or_default();
    let seats: Vec<super::lint::attest::Seat> = super::sangha::parse_electors(&electors)
        .into_iter()
        .filter(|r| !r.key.is_empty())
        .map(|r| super::lint::attest::Seat {
            branch: r.branch,
            key: r.key,
        })
        .collect();
    let file = super::lint::attest::allowed_signers(&seats);
    if file.is_empty() {
        // The registry binds no key: nothing to subtract, and no second read.
        return HashSet::new();
    }
    let everything = || good.iter().map(|s| s.to_string()).collect();
    let Some(generated) = super::lint::attest::Generated::write(&file) else {
        return everything();
    };
    let principals: HashSet<&str> = seats.iter().map(|s| s.branch.as_str()).collect();
    let Some(text) = log_no_walk(
        crate::git::Git::new(root).config(
            "gpg.ssh.allowedSignersFile",
            generated.0.to_string_lossy().into_owned(),
        ),
        "%H%x00%G?%x00%GS",
        good,
    ) else {
        return everything();
    };
    records(&text)
        .filter_map(|record| {
            let f: Vec<&str> = record.split('\0').collect();
            match f[..] {
                [sha, "G", signer] if principals.contains(signer) => Some(sha.to_string()),
                _ => None,
            }
        })
        .collect()
}

/// `git log --no-walk` over `commits`, given on stdin, one record per commit ending in
/// `%x1e`.
fn log_no_walk(git: crate::git::Git, format: &str, commits: &[&str]) -> Option<String> {
    let mut stdin = commits.join("\n");
    stdin.push('\n');
    let out = git
        .args([
            "log",
            "--no-walk=unsorted",
            "--stdin",
            &format!("--format={format}%x1e"),
        ])
        .stdin(stdin)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The `%x1e`-terminated records of [`log_no_walk`]'s output, each with the newline git puts
/// between commits removed.
fn records(text: &str) -> impl Iterator<Item = &str> {
    text.split('\x1e')
        .map(|r| r.trim_start_matches('\n'))
        .filter(|r| !r.is_empty())
}

/// RFC-0078 §7: scratch repositories, one per row of §2's landing table, one per absent case
/// in §5, and the signature cases of §3 and §4.
///
/// Every repository sets its identity and `commit.gpgsign=false` as its own local config, and
/// signs only where a test passes `-S`, so neither the runner's lack of an identity nor a
/// developer's global signing configuration changes what is measured.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{git, git_out, write};
    use std::path::PathBuf;

    const FILE: &str = ".yidam/corpus/concept.ont.yml";
    const PERSON: &str = "person@example.com";
    const TOOL: &str = "propose <propose@yidam>";

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.email", PERSON]);
        git(&root, &["config", "user.name", "Person"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        git(&root, &["config", "tag.gpgsign", "false"]);
        git(&root, &["config", "gpg.format", "ssh"]);
        (tmp, root)
    }

    /// Stage everything and commit with `extra` flags, returning the new `HEAD`.
    fn commit_with(root: &Path, msg: &str, extra: &[&str]) -> String {
        git(root, &["add", "-A"]);
        let mut args = vec!["commit", "-q", "--allow-empty", "-m", msg];
        args.extend_from_slice(extra);
        git(root, &args);
        head(root)
    }

    fn person(root: &Path, msg: &str) -> String {
        commit_with(root, msg, &[])
    }

    fn tool(root: &Path, msg: &str) -> String {
        commit_with(root, msg, &["--author", TOOL])
    }

    fn head(root: &Path) -> String {
        git_out(root, &["rev-parse", "HEAD"])
    }

    /// A class file with properties `a` and `m`, `a` described as `a_says`, and one edge.
    fn class_file(a_says: &str, extra: &str) -> String {
        format!(
            "class: concept\nlabel: Concept\ndescription: An idea.\nproperties:\n  - name: a\n    \
             type: string\n    description: {a_says}\n  - name: m\n    type: string\n    \
             description: Middle.\n{extra}edges:\n  - relationship: sources-from\n    target: \
             source\n    direction: out\n"
        )
    }

    const B: &str = "  - name: b\n    type: string\n    description: Drafted by a tool.\n";

    fn review(root: &Path) -> ClassReview {
        read(root).of("concept").cloned().unwrap_or_default()
    }

    fn of(state: ReviewState, commit: &str) -> Option<Review> {
        Some(Review {
            state,
            commit: commit.to_string(),
            agents: Vec::new(),
        })
    }

    /// The baseline every landing test starts from: a person's commit of the class, and a
    /// `propose/x` branch where the tool adds property `b`.
    fn baseline_and_branch() -> (tempfile::TempDir, PathBuf, String, String) {
        let (tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        let base = person(&root, "seed");
        git(&root, &["switch", "-q", "-c", "propose/x"]);
        write(&root, FILE, &class_file("First.", B));
        let drafted = tool(&root, "propose: add b");
        git(&root, &["switch", "-q", "main"]);
        (tmp, root, base, drafted)
    }

    /// Each file is read at its path from the top, and a directory's name may start with a space
    /// (#2952).
    #[cfg(unix)]
    #[test]
    fn a_class_below_a_directory_that_starts_with_a_space_is_reviewed() {
        let (_tmp, top) = repo();
        let root = top.join(" sub");
        write(&root, FILE, &class_file("First.", ""));
        person(&top, "seed");
        write(&root, FILE, &class_file("First.", B));
        let drafted = tool(&top, "propose: add b");
        assert_eq!(
            review(&root).property("b").cloned(),
            of(ReviewState::Drafted, &drafted)
        );
    }

    // ── §2's landing table ───────────────────────────────────────────────────────────────

    #[test]
    fn a_merge_with_the_file_untouched_on_the_baseline_is_left_out() {
        let (_tmp, root, base, drafted) = baseline_and_branch();
        write(&root, "other.md", "elsewhere\n");
        person(&root, "unrelated");
        git(
            &root,
            &["merge", "-q", "--no-ff", "-m", "merge", "propose/x"],
        );
        let r = review(&root);
        assert_eq!(r.property("b").cloned(), of(ReviewState::Drafted, &drafted));
        assert_eq!(r.property("a").cloned(), of(ReviewState::Unattested, &base));
        assert_eq!(r.class().cloned(), of(ReviewState::Unattested, &base));
    }

    #[test]
    fn a_kept_merge_passes_the_branch_declaration_to_its_branch_parent() {
        let (_tmp, root, _base, drafted) = baseline_and_branch();
        write(&root, FILE, &class_file("Edited on main.", ""));
        let edited = person(&root, "edit a");
        git(
            &root,
            &["merge", "-q", "--no-ff", "-m", "merge", "propose/x"],
        );
        let merge = head(&root);
        let text = std::fs::read_to_string(root.join(FILE)).unwrap();
        assert!(text.contains("Edited on main.") && text.contains("Drafted by a tool."));
        let r = review(&root);
        assert_eq!(r.property("b").cloned(), of(ReviewState::Drafted, &drafted));
        assert_eq!(
            r.property("a").cloned(),
            of(ReviewState::Unattested, &edited)
        );
        // The merge changed nothing itself, so it writes nothing.
        for p in ["a", "b", "m"] {
            assert_ne!(r.property(p).unwrap().commit, merge, "{p}");
        }
    }

    #[test]
    fn a_declaration_reworded_in_the_merge_is_written_by_the_merge() {
        let (_tmp, root, _base, drafted) = baseline_and_branch();
        write(&root, FILE, &class_file("Edited on main.", ""));
        person(&root, "edit a");
        // A conflict settled by hand: the person writes a third wording of `a`.
        git(
            &root,
            &[
                "merge",
                "-q",
                "--no-ff",
                "--no-commit",
                "-s",
                "ours",
                "propose/x",
            ],
        );
        write(&root, FILE, &class_file("Settled by hand.", B));
        let merge = person(&root, "merge, settling a");
        let r = review(&root);
        assert_eq!(
            r.property("a").cloned(),
            of(ReviewState::Unattested, &merge)
        );
        assert_eq!(r.property("b").cloned(), of(ReviewState::Drafted, &drafted));
    }

    #[test]
    fn a_fast_forward_keeps_the_tools_commit() {
        let (_tmp, root, _base, drafted) = baseline_and_branch();
        git(&root, &["merge", "-q", "--ff-only", "propose/x"]);
        assert_eq!(
            review(&root).property("b").cloned(),
            of(ReviewState::Drafted, &drafted)
        );
    }

    #[test]
    fn a_cherry_pick_is_a_new_writer_that_keeps_the_author() {
        let (_tmp, root, _base, drafted) = baseline_and_branch();
        write(&root, "other.md", "elsewhere\n");
        person(&root, "unrelated");
        git(&root, &["cherry-pick", &drafted]);
        let picked = head(&root);
        assert_ne!(picked, drafted);
        assert_eq!(
            review(&root).property("b").cloned(),
            of(ReviewState::Drafted, &picked)
        );
    }

    #[test]
    fn an_amend_that_keeps_the_author_stays_drafted() {
        let (_tmp, root, _base, drafted) = baseline_and_branch();
        git(&root, &["merge", "-q", "--ff-only", "propose/x"]);
        write(&root, "note.md", "a person's addition\n");
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "--amend", "--no-edit"]);
        let amended = head(&root);
        assert_ne!(amended, drafted);
        assert_eq!(
            git_out(&root, &["log", "-1", "--format=%ae %ce"]),
            format!("propose@yidam {PERSON}")
        );
        assert_eq!(
            review(&root).property("b").cloned(),
            of(ReviewState::Drafted, &amended)
        );
    }

    /// A tool commit carrying the trailer, on `propose/x`, squashed onto `main` by a person
    /// under the message `msg`.
    fn squashed(msg: &str) -> (tempfile::TempDir, PathBuf, String) {
        let (tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        person(&root, "seed");
        git(&root, &["switch", "-q", "-c", "propose/x"]);
        write(&root, FILE, &class_file("First.", B));
        tool(
            &root,
            "propose: add b\n\nProposed-from: .yidam/corpus/concept/x.yml",
        );
        write(&root, "second.md", "a second commit\n");
        tool(&root, "propose: a second step");
        git(&root, &["switch", "-q", "main"]);
        git(&root, &["merge", "-q", "--squash", "propose/x"]);
        let squash = person(&root, msg);
        assert_eq!(git_out(&root, &["log", "-1", "--format=%ae"]), PERSON);
        (tmp, root, squash)
    }

    #[test]
    fn a_squash_that_keeps_the_message_keeps_the_trailer() {
        let (_tmp, root, squash) =
            squashed("propose: add b\n\nProposed-from: .yidam/corpus/concept/x.yml");
        assert_eq!(
            review(&root).property("b").cloned(),
            of(ReviewState::Drafted, &squash)
        );
    }

    #[test]
    fn a_squash_that_rewrites_the_message_reads_as_the_squasher() {
        let (_tmp, root, squash) = squashed("land propose/x");
        assert_eq!(
            review(&root).property("b").cloned(),
            of(ReviewState::Unattested, &squash)
        );
    }

    // ── §1 and §2: what counts as a change ─────────────────────────────────────────────────

    #[test]
    fn a_restored_wording_is_written_by_the_commit_that_restored_it() {
        let (_tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        person(&root, "v1");
        write(&root, FILE, &class_file("Second.", ""));
        person(&root, "v2");
        write(&root, FILE, &class_file("First.", ""));
        let restored = person(&root, "v1 again");
        assert_eq!(
            review(&root).property("a").cloned(),
            of(ReviewState::Unattested, &restored)
        );
    }

    #[test]
    fn a_reformat_changes_no_writer() {
        let (_tmp, root) = repo();
        let first = "class: concept\nlabel: Concept\ndescription: An idea.\nproperties:\n  \
                     - name: a\n    type: string\n    description: First.\n  - name: m\n    \
                     type: string\nedges:\n  - relationship: sources-from\n    target: source\n    \
                     direction: out\n  - relationship: near\n    target: concept\n";
        write(&root, FILE, first);
        let original = person(&root, "seed");
        // Comments, key order within entries, entry order and flow style, and the top-level
        // keys reordered too.
        let reformatted = "# The concept class.\nedges:\n  - {target: concept, relationship: \
                           near}\n  - direction: out   # authored here\n    target: source\n    \
                           relationship: sources-from\nproperties:\n  - type: string\n    name: \
                           m\n  - description: First.\n    name: a\n    type: string\n\
                           description: An idea.\nlabel: Concept\nclass: concept\n";
        write(&root, FILE, reformatted);
        let reformat = person(&root, "reformat");
        assert_ne!(original, reformat);
        let r = review(&root);
        let want = of(ReviewState::Unattested, &original);
        assert_eq!(r.class().cloned(), want);
        assert_eq!(r.property("a").cloned(), want);
        assert_eq!(r.property("m").cloned(), want);
        assert_eq!(r.edge("sources-from", "source", Some("out")).cloned(), want);
        // An absent direction is part of the key as the empty string.
        assert_eq!(r.edge("near", "concept", None).cloned(), want);
        assert_eq!(r.edge("near", "concept", Some("")).cloned(), want);
        assert!(r.edge("near", "concept", Some("out")).is_none());
    }

    #[test]
    fn an_edit_to_one_property_writes_that_property_alone() {
        let (_tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        let seed = person(&root, "seed");
        write(&root, FILE, &class_file("Second.", ""));
        let edit = person(&root, "edit a");
        let r = review(&root);
        assert_eq!(r.property("a").cloned(), of(ReviewState::Unattested, &edit));
        assert_eq!(r.property("m").cloned(), of(ReviewState::Unattested, &seed));
        assert_eq!(
            r.edge("sources-from", "source", Some("out")).cloned(),
            of(ReviewState::Unattested, &seed)
        );
    }

    // ── §5: where history cannot say ──────────────────────────────────────────────────────

    #[test]
    fn outside_a_repository_nothing_is_reviewed() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), FILE, &class_file("First.", ""));
        assert!(read(tmp.path()).of("concept").is_none());
    }

    #[test]
    fn a_shallow_clone_reviews_nothing() {
        let (_tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        person(&root, "v1");
        write(&root, FILE, &class_file("Second.", ""));
        person(&root, "v2");
        assert!(review(&root).property("a").is_some());

        let clones = tempfile::tempdir().unwrap();
        let shallow = clones.path().join("shallow");
        git(
            clones.path(),
            &[
                "clone",
                "-q",
                "--depth",
                "1",
                &format!("file://{}", root.display()),
                "shallow",
            ],
        );
        assert!(crate::git::is_shallow(&shallow));
        assert!(read(&shallow).of("concept").is_none());
    }

    /// A blobless clone has every commit and not every blob: an older revision that cannot be
    /// fetched reads as a file that was not there, and the newest commit as everything's writer.
    #[test]
    fn a_partial_clone_reviews_nothing() {
        let (_tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        person(&root, "v1");
        write(&root, FILE, &class_file("Second.", ""));
        person(&root, "v2");
        git(&root, &["config", "uploadpack.allowFilter", "true"]);

        let clones = tempfile::tempdir().unwrap();
        git(
            clones.path(),
            &[
                "clone",
                "-q",
                "--filter=blob:none",
                &format!("file://{}", root.display()),
                "partial",
            ],
        );
        let partial = clones.path().join("partial");
        assert!(!crate::git::is_shallow(&partial));
        assert!(read(&partial).of("concept").is_none());
    }

    #[test]
    fn an_uncommitted_edit_is_absent_and_its_neighbours_are_not() {
        let (_tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        let seed = person(&root, "seed");
        write(&root, FILE, &class_file("Not yet committed.", ""));
        let r = review(&root);
        assert!(r.property("a").is_none());
        assert_eq!(r.property("m").cloned(), of(ReviewState::Unattested, &seed));

        // An overlay the caller holds is read the same way as the file on disk.
        let class = Class::parse(FILE, class_file("First.", B));
        let overlaid = reviews(&root, &[class]);
        let r = overlaid.of("concept").unwrap();
        assert!(r.property("b").is_none());
        assert_eq!(r.property("a").cloned(), of(ReviewState::Unattested, &seed));
    }

    #[test]
    fn an_untracked_class_file_is_absent() {
        let (_tmp, root) = repo();
        write(
            &root,
            ".yidam/corpus/other.ont.yml",
            "class: other\nlabel: Other\n",
        );
        person(&root, "seed");
        write(&root, FILE, &class_file("First.", ""));
        let all = read(&root);
        assert!(all.of("concept").is_none());
        assert!(all.of("other").and_then(ClassReview::class).is_some());
    }

    #[test]
    fn a_shared_key_has_no_review() {
        let (_tmp, root) = repo();
        let dup = "  - name: a\n    type: string\n    description: Again.\n";
        write(&root, FILE, &class_file("First.", dup));
        let seed = person(&root, "seed");
        let r = review(&root);
        assert!(r.property("a").is_none());
        assert_eq!(r.property("m").cloned(), of(ReviewState::Unattested, &seed));
        assert_eq!(r.class().cloned(), of(ReviewState::Unattested, &seed));
    }

    /// A revision that does not parse holds no declarations, so the declaration it broke is
    /// written again by the commit that repaired it.
    #[test]
    fn an_unparseable_revision_holds_nothing() {
        let (_tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        person(&root, "seed");
        write(&root, FILE, "class: concept\nlabel: \"unclosed\n");
        person(&root, "break it");
        write(&root, FILE, &class_file("First.", ""));
        let repair = person(&root, "repair");
        assert_eq!(
            review(&root).property("a").cloned(),
            of(ReviewState::Unattested, &repair)
        );
    }

    #[test]
    fn the_field_serializes_as_the_rfc_writes_it() {
        let r = Review {
            state: ReviewState::Drafted,
            commit: "8d35441c0a6b4d0e9d5c2f1a7b3e6c9d0f4a2b18".into(),
            agents: Vec::new(),
        };
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"state":"drafted","commit":"8d35441c0a6b4d0e9d5c2f1a7b3e6c9d0f4a2b18"}"#
        );
        for (s, w) in [
            (ReviewState::Attested, "\"attested\""),
            (ReviewState::Unattested, "\"unattested\""),
        ] {
            assert_eq!(serde_json::to_string(&s).unwrap(), w);
        }
    }

    // ── §3 and §4: signatures ─────────────────────────────────────────────────────────────

    struct Key {
        private: PathBuf,
        public: String,
    }

    /// A keypair made in the scratch directory, as `attest.rs`'s signing tests make theirs.
    fn keygen(dir: &Path, name: &str) -> Key {
        let private = dir.join(name);
        let ok = std::process::Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", name, "-f"])
            .arg(&private)
            .status()
            .expect("ssh-keygen is on PATH — git cannot make or check an SSH signature without it")
            .success();
        assert!(ok, "ssh-keygen failed");
        let public = std::fs::read_to_string(private.with_extension("pub")).unwrap();
        let public = public
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
        Key { private, public }
    }

    /// The clone trusts `trusted`, through an allowed-signers file outside the repository
    /// named in this repository's own config alone.
    fn trust(root: &Path, keys: &Path, trusted: &Key) {
        let file = keys.join("allowed_signers");
        std::fs::write(
            &file,
            format!("{PERSON} namespaces=\"git\" {}\n", trusted.public),
        )
        .unwrap();
        git(
            root,
            &[
                "config",
                "gpg.ssh.allowedSignersFile",
                &file.to_string_lossy(),
            ],
        );
    }

    /// Commit the class, signed with `key`, under `author` when one is given.
    fn signed(root: &Path, key: &Key, author: Option<&str>) -> String {
        signed_saying(root, key, author, "a signed edit")
    }

    /// [`signed`], under the message `msg`.
    fn signed_saying(root: &Path, key: &Key, author: Option<&str>, msg: &str) -> String {
        // `-S<keyid>`: for SSH signing the key id is the private key's path.
        let signing = format!("-S{}", key.private.display());
        let mut extra = vec![signing.as_str()];
        if let Some(a) = author {
            extra.extend(["--author", a]);
        }
        write(root, FILE, &class_file("Signed.", ""));
        let sha = commit_with(root, msg, &extra);
        assert_ne!(
            git_out(root, &["log", "-1", "--format=%G?"]),
            "N",
            "the commit was not signed"
        );
        sha
    }

    #[test]
    fn a_trusted_key_attests() {
        let keys = tempfile::tempdir().unwrap();
        let k = keygen(keys.path(), "person");
        let (_tmp, root) = repo();
        trust(&root, keys.path(), &k);
        let sha = signed(&root, &k, None);
        assert_eq!(
            review(&root).property("a").cloned(),
            of(ReviewState::Attested, &sha)
        );
    }

    #[test]
    fn a_key_the_clone_does_not_trust_is_unattested() {
        let keys = tempfile::tempdir().unwrap();
        let trusted = keygen(keys.path(), "trusted");
        let unknown = keygen(keys.path(), "unknown");
        let (_tmp, root) = repo();
        trust(&root, keys.path(), &trusted);
        let sha = signed(&root, &unknown, None);
        assert_eq!(git_out(&root, &["log", "-1", "--format=%G?"]), "U");
        assert_eq!(
            review(&root).property("a").cloned(),
            of(ReviewState::Unattested, &sha)
        );
    }

    #[test]
    fn the_tool_signal_beats_a_signature() {
        let keys = tempfile::tempdir().unwrap();
        let k = keygen(keys.path(), "person");
        let (_tmp, root) = repo();
        trust(&root, keys.path(), &k);
        let sha = signed(&root, &k, Some(TOOL));
        assert_eq!(git_out(&root, &["log", "-1", "--format=%G?"]), "G");
        assert_eq!(
            review(&root).property("a").cloned(),
            of(ReviewState::Drafted, &sha)
        );
    }

    /// A key the clone trusts and a seat binds is a seat's: `dispatch` has an operator land a
    /// keyed seat's proposal signed, and that signature is not a person's.
    #[test]
    fn a_seat_key_is_unattested() {
        let keys = tempfile::tempdir().unwrap();
        let k = keygen(keys.path(), "seat");
        let person_key = keygen(keys.path(), "person");
        let (_tmp, root) = repo();
        trust(&root, keys.path(), &k);
        write(
            &root,
            ".yidam/sangha/electors.md",
            &format!(
                "| Name | Branch | Kind | Key |\n|---|---|---|---|\n| auditor | ma/auditor | \
                 human | {} |\n",
                k.public
            ),
        );
        let sha = signed(&root, &k, None);
        assert_eq!(git_out(&root, &["log", "-1", "--format=%G?"]), "G");
        assert_eq!(
            review(&root).property("a").cloned(),
            of(ReviewState::Unattested, &sha)
        );

        // The registry binding a key subtracts that key alone: a person's key, trusted too,
        // still attests beside it.
        let both = keys.path().join("allowed_signers");
        std::fs::write(
            &both,
            format!(
                "{PERSON} namespaces=\"git\" {}\n{PERSON} namespaces=\"git\" {}\n",
                k.public, person_key.public
            ),
        )
        .unwrap();
        write(&root, FILE, &class_file("Signed by a person.", ""));
        let mine = commit_with(
            &root,
            "a person's edit",
            &[&format!("-S{}", person_key.private.display())],
        );
        assert_eq!(
            review(&root).property("a").cloned(),
            of(ReviewState::Attested, &mine)
        );
    }

    // ── §8: the agents a writer commit names ───────────────────────────────────────────────

    const CLAUDE: &str = "Claude Opus 5.6 <noreply@anthropic.com>";
    const CODEX: &str = "Codex <noreply@openai.com>";
    const ADA: &str = "Ada <ada@example.com>";

    /// The review of property `a` as a consumer reads it, so an absent key is seen as absent.
    fn a_as_json(root: &Path) -> serde_json::Value {
        serde_json::to_value(review(root).property("a")).unwrap()
    }

    /// Commit a wording of `a` no commit has held, under `msg`, and read its review.
    fn worded(root: &Path, wording: &str, msg: &str) -> (String, serde_json::Value) {
        write(root, FILE, &class_file(wording, ""));
        let sha = person(root, msg);
        (sha, a_as_json(root))
    }

    #[test]
    fn an_agent_co_author_is_named_beside_a_state_that_does_not_move() {
        let (_tmp, root) = repo();
        let (sha, got) = worded(
            &root,
            "First.",
            &format!("edit\n\nCo-Authored-By: {CLAUDE}"),
        );
        assert_eq!(
            got,
            serde_json::json!({"state": "unattested", "commit": sha, "agents": [CLAUDE]})
        );
    }

    /// The case §6 describes: a machine that signs every commit, and an agent working through it.
    #[test]
    fn a_signed_commit_that_names_an_agent_is_attested_and_says_so() {
        let keys = tempfile::tempdir().unwrap();
        let k = keygen(keys.path(), "person");
        let (_tmp, root) = repo();
        trust(&root, keys.path(), &k);
        let msg = format!("a signed edit\n\nCo-Authored-By: {CLAUDE}");
        let sha = signed_saying(&root, &k, None, &msg);
        assert_eq!(
            a_as_json(&root),
            serde_json::json!({"state": "attested", "commit": sha, "agents": [CLAUDE]})
        );
    }

    #[test]
    fn a_tools_commit_that_names_an_agent_is_drafted_and_says_so() {
        let (_tmp, root) = repo();
        write(&root, FILE, &class_file("First.", ""));
        let sha = tool(&root, &format!("propose: a\n\nCo-Authored-By: {CLAUDE}"));
        assert_eq!(
            a_as_json(&root),
            serde_json::json!({"state": "drafted", "commit": sha, "agents": [CLAUDE]})
        );
    }

    /// A person is never listed: not by an address, not by an agent's name, not by an address
    /// that only holds a known one, and not beside an agent.
    #[test]
    fn a_human_co_author_is_not_an_agent() {
        let (_tmp, root) = repo();
        let people = [
            ADA,
            "Claude Opus <claude@example.com>",
            "Claude <xnoreply@anthropic.com>",
            "Claude <noreply@anthropic.com.example.com>",
            "noreply@anthropic.com <ada@example.com>",
            "Claude noreply@anthropic.com",
        ];
        let lines: String = people
            .iter()
            .flat_map(|p| ["\nCo-Authored-By: ", p])
            .collect();
        let (sha, alone) = worded(&root, "First.", &format!("edit\n{lines}"));
        assert_eq!(
            alone,
            serde_json::json!({"state": "unattested", "commit": sha}),
            "absent, never null or empty"
        );
        let (_, beside) = worded(
            &root,
            "Second.",
            &format!("edit\n{lines}\nCo-Authored-By: {CLAUDE}"),
        );
        assert_eq!(beside["agents"], serde_json::json!([CLAUDE]));
    }

    #[test]
    fn two_agents_are_both_named_in_the_order_written() {
        let (_tmp, root) = repo();
        let (_, got) = worded(
            &root,
            "First.",
            &format!(
                "edit\n\nCo-Authored-By: {CODEX}\nCo-Authored-By: {ADA}\nCo-Authored-By: {CLAUDE}"
            ),
        );
        assert_eq!(got["agents"], serde_json::json!([CODEX, CLAUDE]));
    }

    #[test]
    fn the_key_and_the_address_match_in_any_case_and_the_line_is_kept_as_written() {
        let (_tmp, root) = repo();
        let shouted = "Some Model 9 <NoReply@Anthropic.COM>";
        let (_, got) = worded(
            &root,
            "First.",
            &format!("edit\n\nco-authored-by: {shouted}"),
        );
        assert_eq!(got["agents"], serde_json::json!([shouted]));
    }

    /// git says where the trailer block is. A co-author line above the last paragraph is text.
    #[test]
    fn a_co_author_line_in_the_body_is_not_a_trailer() {
        let (_tmp, root) = repo();
        let quoted = format!("edit\n\nCo-Authored-By: {CLAUDE}\n\nThe line above is quoted.");
        let (sha, body) = worded(&root, "First.", &quoted);
        assert_eq!(
            body,
            serde_json::json!({"state": "unattested", "commit": sha})
        );
        let (_, both) = worded(
            &root,
            "Second.",
            &format!("{quoted}\n\nCo-Authored-By: {CODEX}"),
        );
        assert_eq!(both["agents"], serde_json::json!([CODEX]));
    }

    /// The field speaks for the writer alone (§2): a person who rewords an agent's declaration
    /// is its writer, and the declaration they left keeps the agent's commit.
    #[test]
    fn a_person_who_rewords_an_agents_declaration_is_its_writer() {
        let (_tmp, root) = repo();
        let (agent, _) = worded(
            &root,
            "First.",
            &format!("edit\n\nCo-Authored-By: {CLAUDE}"),
        );
        let (sha, reworded) = worded(&root, "In a person's words.", "reword a");
        assert_eq!(
            reworded,
            serde_json::json!({"state": "unattested", "commit": sha})
        );
        assert_eq!(
            serde_json::to_value(review(&root).property("m")).unwrap(),
            serde_json::json!({"state": "unattested", "commit": agent, "agents": [CLAUDE]})
        );
    }
}
