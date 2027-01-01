//! When each node last had something pointing at it.
//!
//! `orphan-in` says a node is uncited. It cannot say for how long, and the difference is the
//! whole reading: a node uncited for five commits is a breadth sweep in progress and entirely
//! healthy, while one uncited for two hundred is over-collection. A derived repository's
//! `orphan-in` rate rose from 22% to 36% across its life and the rise was twelve `recording`
//! nodes landing in a single sweep — indistinguishable, from the level alone, from a corpus
//! decaying.
//!
//! The exact quantity is *when the last inbound edge disappeared*, which needs the graph
//! replayed rather than the node's age. The two differ whenever a node was cited and later
//! orphaned, and only the first is the thing anyone wants to know.
//!
//! ## Why this is affordable
//!
//! In-degree changes only when a corpus file changes, so the replay is sized by file
//! revisions and not by commits × nodes. A repository at 695 commits holds **582** corpus
//! file-revisions over its whole history, and `git log --raw` names the post-image blob of
//! each in one pass. Those blobs are read through a single `git cat-file --batch`, so the
//! whole replay is two subprocesses regardless of history length.
//!
//! It is nonetheless not free, and `orphan-in` on a healthy corpus has nothing to explain —
//! so [`super::run_checks`] calls this only when there are orphans to date.
//!
//! The sizing has to hold for a fold as well as for the walk. A fold visits every live node
//! in every frame, so a predicate that parses the node costs commits × nodes parses, however
//! cheaply the blobs were read. [`open_question_age`] did that, and at 603 commits over 4,100
//! nodes it ran for 153 seconds (#2208). It now reads a node only in a frame that could have
//! changed the answer, which a [`Frame`] names in `changed`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;

use anyhow::{bail, Result};

use crate::corpus::resolve_target;

/// One corpus file changing in one commit.
struct Change {
    /// `A`, `M`, `D`, or `R…`. Only the first byte is read.
    status: u8,
    /// Post-image blob. All zeroes for a deletion, which is never read.
    blob: String,
    path: String,
}

/// Whether a repo-relative path is a corpus *instance* — `.yidam/corpus/<class>/<name>.yml`.
///
/// Class definitions sit at depth 1 and end `.ont.yml`; instances sit **at or below** depth 2.
/// Anything else under the corpus (a README, an ACTIONS.md) is not a node and neither points
/// nor is pointed at.
///
/// # Why depth 2 is a floor and not an equality
///
/// [`crate::walk::walk_corpus_instances`] — the live walk, and the definition every check and
/// every present-tense query answers from — accepts `e.depth() >= 2`. This required exactly
/// two, and the two are separate answers to *what is in the corpus*: a node at
/// `.yidam/corpus/<class>/<sub>/<name>.yml` exists at HEAD, is read by the gate, resolves as
/// a `links:` target, and disappeared at every revision reconstructed through here. `--at
/// HEAD` on a clean tree stopped being the identity, and any relative edge into such a node
/// dangled historically while resolving live — the disagreement RFC-0018 requires the
/// historical path never to produce silently.
pub(crate) fn is_instance(path: &str) -> bool {
    let Some(rest) = path.strip_prefix(".yidam/corpus/") else {
        return false;
    };
    rest.ends_with(".yml") && !rest.ends_with(".ont.yml") && rest.contains('/')
}

/// The link targets a node declares, as repo-relative normalized paths.
///
/// Targets are written relative to the file that declares them, which is what makes
/// `../class/x.yml` and `class/x.yml` the same edge. Resolved here exactly as
/// [`super::checks::orphan_in`] resolves them, so the replay and the check cannot come to
/// disagree about what points at what.
fn targets_of(links: &[(String, String)]) -> HashSet<String> {
    links.iter().map(|(_, target)| target.clone()).collect()
}

/// The links a node declares, as `(relationship, target)` in the order the file wrote them.
///
/// The target is resolved as [`targets_of`] describes. A link that names no relationship
/// carries an empty one, which is how the live corpus reads it. A link with no `target:` is
/// dropped, as [`crate::corpus::Edges::build`] drops it.
///
/// A revision that does not parse is the default instance and contributes no edges. It was
/// committed and the corpus survived it; refusing to replay the history because one blob is
/// malformed would lose every date after it.
fn links_of(path: &str, inst: &crate::parse::CorpusInstance) -> Vec<(String, String)> {
    inst.links
        .iter()
        .flatten()
        .filter_map(|l| {
            let target = l.target.as_ref()?;
            Some((
                l.relationship.clone().unwrap_or_default(),
                crate::paths::slash(&resolve_target(Path::new(path), target)),
            ))
        })
        .collect()
}

/// One commit's worth of corpus change.
struct CommitChanges {
    sha: String,
    ts: i64,
    changes: Vec<Change>,
}

/// `git log --raw` over the corpus, oldest first.
///
/// # Why a renamed node is a new node here
///
/// `--no-renames` makes every move a deletion and an addition. A `git mv` and a delete plus
/// add are the same commit to git, so the replay treats them the same way (#1171). The node at
/// the new path starts from the commit that put it there.
///
/// That is path identity, and it is the corpus's own. A node's id is its path, a `links:`
/// target names a path, and [`crate::cmd::query::at`] rebuilds a past tree by path. Before the
/// rename, no edge could name the new path. So "uncited since before it existed" is not a
/// state the graph could have been in. Pairing the two halves would need `-M`'s similarity
/// index, and that gives up once the text changes by half. The pairing would then hold for a
/// light edit and break for a heavy one, which is the blindness #1171 set out to remove.
///
/// # Why an age can still cross a move
///
/// The frames stay path-keyed. The age folds do not have to, because a node can declare the
/// node it continues: `yidam rename` writes `moved-from:` into the moved file, naming the old
/// path the way a `target:` would (#1180). A rename is not a citation and does not answer a
/// question, so an orphan or an open question that was only moved keeps its count. The
/// declaration is text in the node, so a `git mv` and a delete plus add with every line
/// rewritten carry alike, and so does a squash or a rebase. See [`age_while`].
///
/// A move that declares nothing still restarts, as `migrate`'s class rename does (#1192):
/// `orphan-in`'s escalation and `due`'s questions clock both read the count.
/// [`super::scope::adding_commits`] carries identity by another route, because a resolution
/// record has one apart from its path: its evolution.
///
/// A listing git could not give is an error, and only `lint` reads it as one (#3106). Every
/// other caller takes it for an empty history.
fn change_stream(root: &Path) -> Result<Vec<CommitChanges>> {
    changes_under(root, ".yidam/corpus", &[], &["HEAD"])
}

/// [`change_stream`], over any one directory and the history of any `heads`, with `walk` added to
/// the `git log` flags.
fn changes_under(
    root: &Path,
    dir: &str,
    walk: &[&str],
    heads: &[&str],
) -> Result<Vec<CommitChanges>> {
    // `--relative` because git names a path from the top of the repository, and a corpus may
    // sit below it (#2826). Every reader of these paths wants them from `root`.
    let listing = crate::git::Git::new(root)
        .args([
            "log",
            "--reverse",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--relative",
            "--format=%H %at",
        ])
        .args(walk)
        .revs(heads)
        .paths([dir])
        .nul_fields()
        .map_err(|why| super::unread::said("log", &why))?;

    Ok(crate::git::raw_changes(listing)
        .into_iter()
        .map(|(head, changes)| {
            let (sha, ts) = head.split_once(' ').unwrap_or((&head, ""));
            CommitChanges {
                sha: sha.to_string(),
                ts: ts.parse().unwrap_or(0),
                changes: changes
                    .into_iter()
                    .map(|c| Change {
                        status: c.status,
                        blob: c.dst,
                        path: c.path,
                    })
                    .collect(),
            }
        })
        .collect())
}

/// Read many blobs in one `git cat-file --batch`: what git returned, and nothing about what it
/// did not.
///
/// One subprocess for the whole history. Feeding these one at a time is the difference
/// between a replay that costs milliseconds and one that costs a subprocess per revision.
///
/// Shared with [`crate::cmd::query::at`], which reconstructs a whole tree rather than a
/// stream of changes but reads its blobs the same way and for the same reason.
///
/// **A name absent from the answer was not returned, for whatever reason.** A check that would
/// take that for an empty file, or for no file, asks [`blobs`] or [`files_at`] instead (#3106).
pub(crate) fn read_blobs(root: &Path, shas: &[String]) -> HashMap<String, String> {
    batch(root, shas).found
}

/// The blobs these object ids name, or why git could not return one of them (#3106).
///
/// The ids are git's own, out of a listing, so an object it does not have is a failure and not
/// an answer.
pub(crate) fn blobs(root: &Path, ids: &[String]) -> Result<HashMap<String, String>> {
    let read = batch(root, ids);
    if let Some(why) = read.failed {
        return Err(why);
    }
    match read.missing.first() {
        Some(id) => bail!("`git cat-file` failed: the object {id} is missing or unreadable"),
        None => Ok(read.found),
    }
}

/// The files these `<rev>:<path>` names hold, each path from the top of the repository, or why
/// git could not read one (#3106).
///
/// A file the revision does not hold is absent from the answer, and so is every file of a
/// revision this clone does not have. `cat-file` says `missing` of those, and it says the same
/// word, and exits zero, of a file whose blob or tree it cannot read. So where a revision that
/// is here came back without a file, `rev-list` walks the trees to that path and says whether
/// there is one. That is one process more, and only where something was missing.
pub(crate) fn files_at(root: &Path, names: &[String]) -> Result<HashMap<String, String>> {
    let commit = |rev: &str| format!("{rev}^{{commit}}");
    let split = |name: &str| {
        let (rev, path) = name.split_once(':')?;
        Some((rev.to_string(), path.to_string()))
    };
    let revs: BTreeSet<String> = names
        .iter()
        .filter_map(|n| Some(commit(&split(n)?.0)))
        .collect();
    let asked: Vec<String> = names.iter().cloned().chain(revs).collect();
    let mut read = batch(root, &asked);
    if let Some(why) = read.failed {
        return Err(why);
    }
    let (mut trees, mut paths) = (BTreeSet::new(), BTreeSet::new());
    for (rev, path) in read.missing.iter().filter_map(|n| split(n)) {
        if let Some(oid) = read.oids.get(&commit(&rev)) {
            // The tree and not the commit: from a commit, `rev-list` lists what the path held in
            // each ancestor too, and a file since removed would read as one it cannot return.
            trees.insert(format!("{oid}^{{tree}}"));
            paths.insert(path);
        }
    }
    if !trees.is_empty() {
        let returned: HashSet<&String> = read.oids.values().collect();
        let held = crate::git::Git::new(root)
            .args(["rev-list", "--objects"])
            .revs(&trees)
            .paths_from_top(&paths)
            .run()
            .map_err(|why| super::unread::said("rev-list", &why))?;
        for (oid, path) in held.lines().filter_map(|l| l.split_once(' ')) {
            if paths.contains(path) && !returned.contains(&oid.to_string()) {
                bail!("`git cat-file` failed: the object {oid} is missing or unreadable");
            }
        }
    }
    read.found.retain(|name, _| !name.ends_with("^{commit}"));
    Ok(read.found)
}

/// What one `git cat-file --batch` said.
#[derive(Default)]
struct Batch {
    /// The text of each name git returned an object for, where it is text.
    found: HashMap<String, String>,
    /// The object id of each name git returned an object for.
    oids: HashMap<String, String>,
    /// The names git answered and returned no object for.
    missing: Vec<String>,
    /// Why git stopped before it had answered every name, where it did.
    failed: Option<anyhow::Error>,
}

fn batch(root: &Path, names: &[String]) -> Batch {
    let mut read = Batch::default();
    // Requests are line-delimited. A name containing a newline would be two.
    let names = names.iter().filter(|s| !s.contains('\n'));
    let requested = names.clone().cloned().collect();
    read.failed = stream_batch(root, requested, |objects| {
        for (name, object) in names.zip(objects) {
            let Some((oid, text)) = object else {
                read.missing.push(name.clone());
                continue;
            };
            read.oids.insert(name.clone(), oid);
            if let Some(text) = text {
                read.found.insert(name.clone(), text);
            }
        }
    })
    .err();
    read
}

/// One reply per request, in order. A missing object differs from a non-UTF8 object.
/// Keep this distinction for strict history reads as well as best-effort callers.
type Reply = Option<(String, Option<String>)>;

fn stream_batch(
    root: &Path,
    requested: Vec<String>,
    consume: impl FnOnce(&mut dyn Iterator<Item = Reply>),
) -> Result<()> {
    if requested.is_empty() {
        consume(&mut std::iter::empty());
        return Ok(());
    }
    let mut child = crate::git::Git::new(root)
        .args(["cat-file", "--batch"])
        .spawn_heard()
        .map_err(|why| super::unread::said("cat-file", &why))?;
    let count = requested.len();
    #[expect(
        clippy::expect_used,
        reason = "`spawn_heard` above set `Stdio::piped()` on stdin, so `take()` is `Some` on a fresh child"
    )]
    let mut stdin = child.stdin.take().expect("piped");
    #[expect(
        clippy::expect_used,
        reason = "`spawn_heard` above set `Stdio::piped()` on stderr, so `take()` is `Some` on a fresh child"
    )]
    let mut stderr = child.stderr.take().expect("piped");
    let writer = std::thread::spawn(move || {
        for s in &requested {
            if writeln!(stdin, "{s}").is_err() {
                return;
            }
        }
    });
    let listener = std::thread::spawn(move || {
        let mut heard = Vec::new();
        let _ = stderr.read_to_end(&mut heard);
        String::from_utf8_lossy(&heard).into_owned()
    });

    #[expect(
        clippy::expect_used,
        reason = "`spawn_heard` above set `Stdio::piped()` on stdout, so `take()` is `Some` on a fresh child"
    )]
    let mut reader = BufReader::new(child.stdout.take().expect("piped"));
    let mut answered = 0;
    let mut replies = std::iter::from_fn(|| {
        if answered == count {
            return None;
        }
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 {
            return None;
        }
        let object = if let Some((oid, _, size)) = crate::git::object_header(&header) {
            let mut buf = vec![0u8; size + 1];
            reader.read_exact(&mut buf).ok()?;
            buf.pop();
            Some((oid.to_string(), String::from_utf8(buf).ok()))
        } else {
            None
        };
        answered += 1;
        Some(object)
    });
    consume(&mut replies);
    drop(reader);
    let _ = writer.join();
    let heard = listener.join().unwrap_or_default();
    let ended = child.wait();
    if answered < count || !ended.is_ok_and(|s| s.success()) {
        return Err(super::unread::said("cat-file", &anyhow::anyhow!(heard)));
    }
    Ok(())
}

/// Whether a repo-relative path is a class definition — `.yidam/corpus/<class>.ont.yml`.
pub(crate) fn is_class(path: &str) -> bool {
    path.strip_prefix(".yidam/corpus/")
        .is_some_and(|r| r.ends_with(".ont.yml") && !r.contains('/'))
}

/// The class a node belongs to, from its repo-relative path: [`crate::paths::class_of_path`].
pub(crate) fn class_of(path: &str) -> String {
    crate::paths::class_of_path(std::path::Path::new(path))
}

/// What a class definition says about being pointed at.
///
/// Three states, and the third is not the absence of the question. A class that declares no
/// `edges:` has said **nothing** about its shape — which is why it is not a source class,
/// and equally why an uncited instance of it is not a finding against a declared
/// expectation. Collapsing "declares no expectation" into "expects to be cited" would
/// report every corpus whose ontology is not filled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expectation {
    /// Declares edges, none inbound: nothing is meant to point at its instances.
    Uncited,
    /// Declares an inbound edge: its instances are meant to be pointed at.
    Cited,
    /// Declares no edges at all. Says nothing, and is not read as saying anything.
    Unstated,
}

impl Expectation {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Uncited => "uncited",
            Self::Cited => "cited",
            Self::Unstated => "unstated",
        }
    }
}

/// What the ontology at this commit says about each class being pointed at.
///
/// Three states, and the third has to survive: a class nothing points at *and* which
/// declares no edges said nothing at all, which is not the same as saying it is a source
/// class. A class that declares no edges but which the ontology points *at*, from the other
/// end, has been spoken for and is `Cited`.
///
/// **Pointed at, not merely named.** That distinction is the whole of #659. This asked
/// "does any edge anywhere carry this class as its `target`", which is direction-blind:
/// `D: {relationship: r, target: C, direction: in}` says instances of `C` point at instances
/// of `D`, and names `C` while saying nothing about anything pointing at `C`. A `C` that
/// declared no edges of its own was read as `Cited` on the strength of it and scored against
/// `uncited == 0` — which is precisely the state the missing entry exists to represent, and
/// `direction: in` is not hypothetical: the reports fixture's own `concept.ont.yml` uses it.
/// [`crate::corpus::pointed_classes`] is the one reading of `direction:`, and both questions
/// now go through it rather than being answered twice.
fn expectations_of(view: &[crate::corpus::EdgeView<'_>]) -> HashMap<String, Expectation> {
    let sources = crate::corpus::source_classes(view);
    let pointed = crate::corpus::pointed_classes(view);
    view.iter()
        .filter_map(|v| {
            if sources.contains(v.name) {
                Some((v.name.to_string(), Expectation::Uncited))
            } else if v.edges.is_empty() && !pointed.contains(v.name) {
                None
            } else {
                Some((v.name.to_string(), Expectation::Cited))
            }
        })
        .collect()
}

/// A class as the replay holds it at one commit.
///
/// **The corpus's own, where the commit wrote the bytes the corpus was read from** (#2743).
/// [`crate::corpus::Class::parse`] is a function of a path and a text and of nothing else, so
/// a blob that is byte for byte the file `lint` has already read, at the same path, parses to
/// the class `lint` already holds. The replay used to parse it again: every class file once
/// more for the commit that last wrote it, which in a corpus nobody has edited since is every
/// class file. An earlier revision of a file is still parsed from its blob.
pub(crate) enum HeldClass<'a> {
    Live(&'a crate::corpus::Class),
    Past(Box<crate::corpus::Class>),
}

impl std::ops::Deref for HeldClass<'_> {
    type Target = crate::corpus::Class;
    fn deref(&self) -> &crate::corpus::Class {
        match self {
            Self::Live(class) => class,
            Self::Past(class) => class,
        }
    }
}

/// The corpus as it stood at one commit.
pub(crate) struct Frame<'a> {
    pub sha: &'a str,
    pub ts: i64,
    /// Every instance node present, and the targets it points at.
    pub out: &'a HashMap<String, HashSet<String>>,
    /// Every instance node present, and its links as `(relationship, target)`.
    ///
    /// [`Self::out`] with the relationship kept. `yidam fit` dates an undeclared relationship
    /// by it (RFC-0080 §3), which a set of targets cannot answer.
    pub links: &'a HashMap<String, Vec<(String, String)>>,
    /// Every class file present, parsed as it stood at this commit, by class name.
    pub classes: &'a BTreeMap<String, HeldClass<'a>>,
    /// Every instance node present, and its content at this commit.
    ///
    /// Borrowed from the one `cat-file --batch` the walk already ran, so carrying it costs a
    /// pointer per live node rather than a second read of history. It exists because
    /// [`open_question_age`] asks a question of the *text* — a `[open]` tag in prose — that
    /// no reduction of the edges can answer.
    pub text: &'a HashMap<String, &'a str>,
    /// Every instance node present, as [`crate::parse::parse_instance`] read it at this commit.
    ///
    /// The one parse of each revision (#2255). The edges above come from it, and a fold that
    /// asks about a node's label, class or `moved-from:` reads it here rather than parsing
    /// the text again.
    pub instances: &'a HashMap<String, crate::parse::CorpusInstance>,
    /// The instance nodes this commit wrote: added, or given new content.
    ///
    /// A fold that asks something of a node's text need not ask again while the text stands,
    /// and without this it cannot tell. A deleted node is not here. It is absent from `text`.
    pub changed: &'a HashSet<&'a str>,
    /// The instance nodes this commit deleted. Each was in the previous frame's `text`,
    /// unless it entered the tree by a commit the walk does not see, such as a merge.
    pub removed: &'a HashSet<&'a str>,
    /// Whether this commit wrote or deleted a class file.
    ///
    /// The fields below that are read off the ontology are carried from the previous frame
    /// when it is false, and so is anything a fold derived from them.
    pub ontology_changed: bool,
    /// Which properties carried an evidence tag **at this commit**, not today.
    ///
    /// A class that grew a `type: claim` property last month did not make last year's
    /// instances open questions retroactively, and reading today's ontology over the whole
    /// walk would date every such question to the commit that added the property. Built per
    /// frame from the class blobs, through the same parser
    /// [`crate::claims::ClaimFields::load`] uses.
    pub claim_fields: &'a crate::claims::ClaimFields,
    /// Every node something points at, and how many nodes do.
    ///
    /// Kept as a count and updated by each commit's edges, where it was the union of every
    /// node's targets rebuilt per frame: a fifth of the questions clock, which never reads it
    /// (#2255). A node no longer pointed at leaves the map, so `contains_key` is "cited".
    pub cited: &'a HashMap<String, usize>,
    /// Classes that declare no inbound edge, whose instances are orphans by design.
    pub source_classes: &'a HashSet<String>,
    /// What each class declares about being pointed at, for the classes that say anything.
    ///
    /// A class absent from this map declared nothing — which is the third state, not a
    /// missing entry. See [`Expectation`].
    pub expectations: &'a HashMap<String, Expectation>,
}

impl Frame<'_> {
    /// Nodes nothing points at, excluding those the ontology says nothing should.
    pub fn orphans(&self) -> impl Iterator<Item = &String> {
        self.out.keys().filter(move |n| {
            !self.cited.contains_key(*n) && !self.source_classes.contains(&class_of(n))
        })
    }
}

/// Rebuild the corpus forward through history, calling `frame` once per commit that touched
/// it.
///
/// The single walk. Both consumers here — the dates `orphan-in` reports and the series
/// `yidam replay` prints — are folds over it, so they cannot come to disagree about what the
/// graph looked like on a given day.
///
/// A history git could not read is an error and no frame is made of it (#3138). Where there is
/// none to read there are no frames.
pub(crate) fn replay(root: &Path, frame: impl FnMut(Frame<'_>)) -> Result<()> {
    if let Some(walk) = super::unread::asked(root, Walk::read(root).map(Some))? {
        fold(&walk, &[], frame);
    }
    Ok(())
}

/// What git said of the corpus's history: every commit that touched it, and each revision of a
/// node or a class those commits wrote.
struct Walk {
    commits: Vec<CommitChanges>,
    blobs: HashMap<String, String>,
}

impl Walk {
    /// The whole of it, or why git could not read it (#3106).
    fn read(root: &Path) -> Result<Self> {
        let commits = change_stream(root)?;
        let blobs = blobs(root, &Self::revisions(&commits))?;
        Ok(Self { commits, blobs })
    }

    /// As much of it as git read. A listing that failed is no commit, and a blob it could not
    /// return is an empty file.
    fn partial(root: &Path) -> Self {
        let commits = change_stream(root).unwrap_or_default();
        let blobs = read_blobs(root, &Self::revisions(&commits));
        Self { commits, blobs }
    }

    fn revisions(commits: &[CommitChanges]) -> Vec<String> {
        let mut seen = HashSet::new();
        commits
            .iter()
            .flat_map(|c| c.changes.iter())
            .filter(|c| c.status != b'D' && (is_instance(&c.path) || is_class(&c.path)))
            .map(|c| c.blob.clone())
            .filter(|b| seen.insert(b.clone()))
            .collect()
    }
}

/// [`replay`] of a walk already read, given the classes the caller has already read from the
/// working tree, so that a commit that wrote one of them as it stands is not a reason to parse
/// it again. See [`HeldClass`].
///
/// A class the caller read as malformed is never taken: its reason may have been rewritten
/// for the reader since ([`crate::corpus::Class::explained`]), and the replay reads no reason.
fn fold(walk: &Walk, live: &[crate::corpus::Class], mut frame: impl FnMut(Frame<'_>)) {
    let Walk { commits, blobs } = walk;
    let live: HashMap<&str, &crate::corpus::Class> = live
        .iter()
        .filter(|c| c.malformed.is_none())
        .map(|c| (c.rel.as_str(), c))
        .collect();

    // Live corpus state, rebuilt forward: each node's outbound targets.
    let mut out: HashMap<String, HashSet<String>> = HashMap::new();
    // The same nodes' content, borrowed from the blobs already read. Kept in step with
    // `out` — every insert and every removal touches both — so a frame cannot show a node
    // whose text is a previous revision's.
    let mut text: HashMap<String, &str> = HashMap::new();
    // And their links with the relationship kept; `out` is this with it dropped.
    let mut links: HashMap<String, Vec<(String, String)>> = HashMap::new();
    // And the parse those came from, kept for the folds.
    let mut instances: HashMap<String, crate::parse::CorpusInstance> = HashMap::new();
    // How many live nodes point at each target: `out` inverted, and kept in step with it.
    let mut cited: HashMap<String, usize> = HashMap::new();
    let cite = |cited: &mut HashMap<String, usize>, targets: &HashSet<String>, by: isize| {
        for t in targets {
            let n = cited.entry(t.clone()).or_default();
            *n = n.saturating_add_signed(by);
            if *n == 0 {
                cited.remove(t);
            }
        }
    };
    // The ontology as it stands, class by class, keyed by the `.ont.yml` stem — which is
    // what an instance's class resolves to, live and here.
    //
    // **Kept rather than reduced on the way in**, because the reduction reads every class at
    // once. An inbound relationship may be declared from either end, so which classes are
    // exempt is a property of the whole ontology at a commit rather than of one file in it.
    // The replay therefore keeps the declarations and derives the answer per frame, through
    // [`crate::corpus::source_classes`] — the same function the check calls, so the two
    // cannot disagree about which classes are exempt. That guarantee held for *exempt* and
    // not for *pointed at*, which the replay went on to answer for itself, direction-blind,
    // and got wrong (#659); both now read [`crate::corpus::pointed_classes`], which is where
    // `direction:` is interpreted and the only place it is.
    //
    // **One [`crate::corpus::Class`] per blob, where this was two parses** (#1116). The
    // replay read each class blob twice — once through a local `edges:` struct and once
    // through `claims::declared_claim_fields` — so a past revision of the ontology was
    // described by two readers that the live corpus had replaced with one. `Class::parse` is
    // the live parse, given a blob instead of a file.
    let mut classes: BTreeMap<String, HeldClass<'_>> = BTreeMap::new();
    // What the frames read off `classes`, derived again only in a frame that changed it.
    let mut ontology: Option<(
        HashSet<String>,
        HashMap<String, Expectation>,
        crate::claims::ClaimFields,
    )> = None;

    for c in commits {
        let mut touched = false;
        let mut ontology_changed = false;
        let mut changed: HashSet<&str> = HashSet::new();
        let mut removed: HashSet<&str> = HashSet::new();
        for ch in &c.changes {
            let content = || blobs.get(&ch.blob).map(String::as_str).unwrap_or("");
            if is_instance(&ch.path) {
                touched = true;
                if ch.status == b'D' {
                    if let Some(was) = out.remove(&ch.path) {
                        cite(&mut cited, &was, -1);
                    }
                    text.remove(&ch.path);
                    links.remove(&ch.path);
                    instances.remove(&ch.path);
                    removed.insert(&ch.path);
                } else {
                    let inst = crate::parse::parse_instance(content());
                    let written = links_of(&ch.path, &inst);
                    let targets = targets_of(&written);
                    cite(&mut cited, &targets, 1);
                    if let Some(was) = out.insert(ch.path.clone(), targets) {
                        cite(&mut cited, &was, -1);
                    }
                    links.insert(ch.path.clone(), written);
                    text.insert(ch.path.clone(), content());
                    instances.insert(ch.path.clone(), inst);
                    changed.insert(&ch.path);
                }
            } else if is_class(&ch.path) {
                touched = true;
                ontology_changed = true;
                // The stem, from the one place that derives it — the same answer
                // `Class::parse` gives the record inserted just below (#1116).
                let name = crate::corpus::Class::name_of(&ch.path);
                match ch.status {
                    b'D' => {
                        classes.remove(&name);
                    }
                    _ => {
                        let held = match live.get(ch.path.as_str()) {
                            Some(class) if class.text == content() => HeldClass::Live(class),
                            _ => HeldClass::Past(Box::new(crate::corpus::Class::parse(
                                ch.path.clone(),
                                content(),
                            ))),
                        };
                        classes.insert(name, held);
                    }
                }
            }
        }
        if !touched {
            continue;
        }
        // Derived whole rather than maintained incrementally: one class's edit can change
        // another class's exemption, so there is nothing to update in place. But only when a
        // class changed, which few commits do.
        if ontology_changed || ontology.is_none() {
            let view: Vec<crate::corpus::EdgeView<'_>> = classes
                .iter()
                .map(|(name, c)| crate::corpus::EdgeView {
                    name,
                    edges: &c.edges,
                })
                .collect();
            ontology = Some((
                crate::corpus::source_classes(&view),
                expectations_of(&view),
                crate::claims::ClaimFields::from_classes(classes.values().map(|c| &**c)),
            ));
        }
        let Some((source_classes, expectations, claim_fields)) = &ontology else {
            continue;
        };
        frame(Frame {
            sha: &c.sha,
            ts: c.ts,
            out: &out,
            links: &links,
            classes: &classes,
            text: &text,
            instances: &instances,
            changed: &changed,
            removed: &removed,
            ontology_changed,
            claim_fields,
            cited: &cited,
            source_classes,
            expectations,
        });
    }
}

/// Every commit that touched the corpus, oldest first.
///
/// The clock a baseline entry ages against, and deliberately the same clock
/// [`uncited_age`] counts in: a commit that changed nothing under `.yidam/corpus` did not
/// decline to pay down corpus debt, because it was not looking at the corpus. Two different
/// counting rules for two ages a reader sees side by side would be a small cruelty.
///
/// The same `git log` the replay already runs: this is the shas of that walk without the blobs.
/// While a merge is open it walks both sides, as the commit that closes it will. An entry the
/// other branch recorded has a clock there, and from `HEAD` alone it would read as gone (#3270).
#[cfg(test)]
pub(crate) fn corpus_commits(root: &Path) -> Vec<String> {
    read_corpus_commits(root).unwrap_or_default()
}

/// [`corpus_commits`], or why git could not list them (#3106). What decides anything asks this
/// one: an empty list here is a repository with no history.
pub(crate) fn read_corpus_commits(root: &Path) -> Result<Vec<String>> {
    let heads = crate::git::next_parents(root);
    let walked = changes_under(root, ".yidam/corpus", &[], &heads)?;
    Ok(walked.into_iter().map(|c| c.sha).collect())
}

/// How many corpus-touching commits have landed since `sha`, counting the one at HEAD.
///
/// `None` when the sha is not in the corpus history at all — a baseline written before a
/// rebase, or hand-edited. An entry whose clock cannot be read is not expired; it is
/// unreadable, and treating unreadable as expired would fail a build over a rewritten
/// history rather than over anything the corpus did. Which of them name no commit at all is
/// [`super::baseline::lost_clocks`]' to say.
pub fn commits_since(commits: &[String], sha: &str) -> Option<usize> {
    let at = commits.iter().position(|c| c == sha)?;
    Some(commits.len() - at)
}

/// The commit something first appeared in, and when it was committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Landing {
    pub sha: String,
    /// Author time, in seconds since the epoch.
    pub ts: i64,
}

/// The first commit to touch a class file and the last. `None` where none ever has.
pub(crate) fn class_landings(root: &Path) -> Result<Option<(Landing, Landing)>> {
    let mut touched = change_stream(root)?
        .into_iter()
        .filter(|c| c.changes.iter().any(|x| is_class(&x.path)))
        .map(|c| Landing {
            sha: c.sha,
            ts: c.ts,
        });
    let Some(first) = touched.next() else {
        return Ok(None);
    };
    let last = touched.next_back().unwrap_or_else(|| first.clone());
    Ok(Some((first, last)))
}

/// How many corpus-touching commits `HEAD` holds that `sha` does not.
///
/// A range and not a position in [`corpus_commits`]: `sha` need not have touched the corpus,
/// and a commit on a branch merged after it is one it did not see, wherever its date falls.
pub(crate) fn corpus_commits_after(root: &Path, sha: &str) -> Result<usize> {
    let counted = crate::git::Git::new(root)
        .args(["rev-list", "--count"])
        .rev(format!("{sha}..HEAD"))
        .paths([".yidam/corpus"])
        .run()
        .map_err(|why| super::unread::said("rev-list", &why))?;
    Ok(counted.parse()?)
}

/// What the replay in [`review_landings`] holds for one path under `.yidam/decisions`.
struct Held {
    id: String,
    /// The first commit whose version of this record was marked, and its place in the replay.
    marked: Option<(usize, Landing)>,
    /// Where in the replay the file was last deleted. `None` while it stands.
    gone: Option<usize>,
}

/// The commit each review was made in, in `records`' order: the first one whose version of
/// the record carries the marker. `None` where no commit holds a marked version.
///
/// The first and never the last, so an edit to a review does not date it again. An unmarked
/// version dates nothing, so marking an old decision is a review made by the marking commit.
///
/// A date crosses to another path only from a file that is gone and answered to the same id,
/// which is a move. While the old file stands, the new one is a copy with a date of its own.
pub(crate) fn review_landings(
    root: &Path,
    records: &[&crate::corpus::DecisionRecord],
) -> Result<Vec<Option<Landing>>> {
    if records.is_empty() {
        return Ok(Vec::new());
    }
    // `-m`, because `git log` prints no changes for a merge and a review can be written in
    // one. It repeats what the branches brought, which the replay already holds, and
    // `--topo-order` is what puts their commits before the merge.
    let commits = changes_under(root, ".yidam/decisions", &["-m", "--topo-order"], &["HEAD"])?;
    let ids: std::collections::BTreeSet<String> = commits
        .iter()
        .flat_map(|c| &c.changes)
        .filter(|x| x.status != b'D')
        .map(|x| x.blob.clone())
        .collect();
    let texts = blobs(root, &ids.into_iter().collect::<Vec<_>>())?;

    let mut held: HashMap<String, Held> = HashMap::new();
    for (at, c) in commits.iter().enumerate() {
        // Deletions first: a move is both halves of one commit, in either order.
        for x in c.changes.iter().filter(|x| x.status == b'D') {
            if let Some(h) = held.get_mut(&x.path) {
                h.gone = Some(at);
            }
        }
        for x in c.changes.iter().filter(|x| x.status != b'D') {
            let Some(text) = texts.get(&x.blob) else {
                continue;
            };
            let record = crate::corpus::DecisionRecord::parse(root.join(&x.path), &x.path, text);
            let id = record.id();
            let before = match held.get(&x.path) {
                Some(h) if h.gone.is_none() => h.marked.clone(),
                _ => carried_date(&held, &id, |_, h| h.gone),
            };
            let marked = before.or_else(|| {
                record.decision.reviews_ontology().then(|| {
                    let landing = Landing {
                        sha: c.sha.clone(),
                        ts: c.ts,
                    };
                    (at, landing)
                })
            });
            held.insert(
                x.path.clone(),
                Held {
                    id,
                    marked,
                    gone: None,
                },
            );
        }
    }

    // The working tree is one more step of the replay, so a move not yet committed keeps its
    // date and a copy not yet committed has none.
    Ok(records
        .iter()
        .map(|r| {
            let marked = match held.get(&r.rel) {
                Some(h) if h.gone.is_none() => h.marked.clone(),
                _ => carried_date(&held, &r.id(), |path, h| {
                    h.gone
                        .or_else(|| (!root.join(path).exists()).then_some(commits.len()))
                }),
            };
            marked.map(|(_, landing)| landing)
        })
        .collect())
}

/// The date a record answering to `id` brings from the path it was moved from: the path most
/// lately gone, since an older one may be a different review that shared the id.
fn carried_date(
    held: &HashMap<String, Held>,
    id: &str,
    gone: impl Fn(&str, &Held) -> Option<usize>,
) -> Option<(usize, Landing)> {
    held.iter()
        .filter(|(_, h)| h.id == id)
        .filter_map(|(path, h)| {
            let (at, landing) = h.marked.as_ref()?;
            Some(((gone(path, h)?, *at), landing))
        })
        .max_by_key(|(order, _)| *order)
        .map(|((_, at), landing)| (at, landing.clone()))
}

/// How long a corpus-state condition has held, for one node.
///
/// **Commits, not days.** [`super::orphan_in_dated`] reports a *date* and deliberately not
/// an age, because an age in days is a function of when you ask: the same corpus renders
/// differently tomorrow and no golden can pin it. A count of commits has neither problem —
/// it is a function of HEAD, so it is reproducible from the repository alone, and it is the
/// unit the measurement document argues in ("a node uncited for five commits is a sweep in
/// progress; one uncited for two hundred is over-collection").
///
/// **Corpus-touching commits.** The replay visits only commits that changed
/// `.yidam/corpus`, and those are the only commits that could have changed whether a node
/// is cited. A commit that touched nothing here is not evidence that the condition
/// survived scrutiny, so counting it would inflate every age in a repository that also
/// holds code — which is every repository bootstrapped in existing-repo mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Age {
    /// The commit at which the condition first held.
    pub sha: String,
    /// That commit's timestamp. The date half of the finding, unchanged.
    pub ts: i64,
    /// Corpus-touching commits it has held for, counting the one at HEAD.
    pub commits: usize,
}

/// For every node present at HEAD, how long nothing has pointed at it — absent when
/// something points at it now.
///
/// A node that has never been cited dates from the commit that added it. A node cited and
/// later orphaned dates from the commit that removed the last edge into it, which is the
/// distinction node age cannot draw.
#[cfg(test)]
pub fn uncited_age(root: &Path) -> HashMap<String, Age> {
    uncited_age_over(root).unwrap()
}

mod uncited;
pub(crate) use uncited::uncited_age_over;

/// Whether a node's content at one commit owes an open question.
///
/// The live predicate, applied to a past revision. `due` lists the owed entries of
/// `open-questions` by node, and [`crate::claims::owes`] is that list's condition; asking it
/// differently here would produce an age for a condition the present-tense reports do not
/// agree is holding. **Owed, not merely open** (RFC-0061): a node that spent two hundred
/// commits wholly unanswerable and gained an owed claim yesterday has owed it for one.
///
/// **Not a duplicate of [`crate::corpus`]'s read** (#1116). The bytes are a blob out of the
/// replay, not a file on disk, and the replay hands them over one frame at a time — there is
/// no corpus to open at a past commit without `query::at`'s tree listing and blob fill per
/// frame, which is a whole corpus reconstructed to answer one predicate. The *record* is the
/// model's: [`crate::corpus::parse_or_default`] is the one place bytes become a
/// [`crate::parse::CorpusInstance`]. Its outcome is dropped, because a node that did not
/// parse at some past commit is not a question at that commit and an age has nowhere to say
/// otherwise.
///
/// The answer comes back with what it was read against, so [`open_question_age`] can tell
/// when it still stands.
fn read_open(
    path: &str,
    content: &str,
    inst: &crate::parse::CorpusInstance,
    fields: &crate::claims::ClaimFields,
) -> Standing {
    #[cfg(test)]
    READS.with(|n| n.set(n.get() + 1));
    let label = inst.label.as_deref().unwrap_or_default();
    // The node's declared class, then its directory. `ClaimFields` is keyed by the
    // `<class>.ont.yml` stem (#1116) and `class_of` reads the directory, which is the same
    // name; the declared field is tried first because that is the lookup `status` and
    // `open-questions` make, and asking differently here would date a condition those
    // reports do not agree is holding. The fallback is this reader's own: a historical node
    // that named no class still lived in a class directory.
    let class = inst.class.clone().unwrap_or_else(|| class_of(path));
    let fields = fields.for_class(&class).to_vec();
    let open = crate::claims::owes(label, content, inst, &fields);
    Standing {
        class,
        fields,
        open,
    }
}

#[cfg(test)]
thread_local! {
    /// How many times [`read_open`] ran on this thread. The cost a test can assert, where a
    /// timing could not be pinned.
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether one node owed a question when it was last read, and what that reading depended on.
///
/// The content is one input and the class's claim fields are the other. `claim_tag: open` in
/// a property is a question only while the class types that property as a claim, so an edit
/// to an `.ont.yml` can open or close a node that no commit touched.
struct Standing {
    /// The class the node resolved to: its declared `class:`, else its directory.
    class: String,
    /// That class's claim fields at the commit of the reading.
    fields: Vec<String>,
    open: bool,
}

/// For every node that owes an open question at HEAD, how long it has been one.
///
/// The third clock `yidam due` reads, and the one that had no machinery. `status` counts
/// open questions and cannot say whether it is counting a question asked this morning or one
/// that has stood unanswered through two hundred commits — which is the whole distinction
/// `docs/post-genesis-measurement.md` draws about residence time.
///
/// **Dated from when it became a question, not from when the node was written.** A node
/// authored a year ago and tagged `[open]` yesterday has been a question for one commit.
/// That is the same distinction [`uncited_age`] draws, for the same reason, and node age
/// cannot draw either.
///
/// **A question that was closed and reopened dates from the reopening.** The condition is
/// read per frame and any commit in which it did not hold ends the residence — an answered
/// question that a later commit reopens is a new question, and carrying the old date would
/// report a corpus as having ignored something it in fact resolved.
///
/// **Read per frame, parsed per revision** (#2208). The condition is still asked of every
/// live node in every frame. The answer is carried from the last frame unless this commit
/// wrote the node or its class's claim fields differ from the ones the answer was read
/// against. Those are the only two inputs [`read_open`] has. The parses are therefore sized
/// by instance revisions, as the walk is, plus one per instance of a class each time that
/// class's claim fields change.
///
/// The fields are compared per class, not the ontology as a whole. Most `.ont.yml` commits
/// leave every class's claim fields as they were, and each would otherwise cost a full
/// re-read of the corpus.
///
/// **Asked per frame only of what could have changed** (#2255). With the answer carried, a
/// node the commit did not write gives the answer it gave last frame unless a class changed,
/// so [`age_while`] asks only the written nodes in any other frame. A read parses nothing:
/// the replay's one parse of the revision is handed to it, and [`crate::claims::owes`]
/// answers a text that cannot hold a question without reading it.
pub fn open_question_age(root: &Path) -> HashMap<String, Age> {
    let mut standing: HashMap<String, Standing> = HashMap::new();
    age_while(
        &Walk::partial(root),
        &[],
        |f, node, content| {
            if !f.changed.contains(node) {
                if let Some(s) = standing.get(node) {
                    if f.claim_fields.for_class(&s.class) == s.fields.as_slice() {
                        return s.open;
                    }
                }
            }
            let parsed;
            let inst = match f.instances.get(node) {
                Some(inst) => inst,
                None => {
                    parsed = crate::parse::parse_instance(content);
                    &parsed
                }
            };
            let read = read_open(node, content, inst, f.claim_fields);
            let open = read.open;
            standing.insert(node.to_string(), read);
            open
        },
        |f| f.ontology_changed,
    )
}

/// For every open record in a class file at HEAD, by file and record id, how long it has been open.
///
/// [`open_question_age`]'s clock for the files that fold does not visit: the same commits are
/// counted, and a record that is removed and comes back dates from its return. Read apart from
/// [`replay`], which would read every instance blob in history to answer about a few class files.
///
/// A record keeps its age when its class file moves, which is one commit deleting the file and
/// writing another that holds the same id.
pub fn class_question_age(root: &Path) -> HashMap<(String, String), Age> {
    let commits = change_stream(root).unwrap_or_default();
    let wanted: std::collections::BTreeSet<String> = commits
        .iter()
        .flat_map(|c| &c.changes)
        .filter(|c| c.status != b'D' && is_class(&c.path))
        .map(|c| c.blob.clone())
        .collect();
    let blobs = read_blobs(root, &wanted.into_iter().collect::<Vec<_>>());

    // By file, then by record id: the commit it opened in, and that commit's place in the count.
    type Opened = HashMap<String, (String, i64, usize)>;
    let mut held: BTreeMap<String, Opened> = BTreeMap::new();
    let mut frames = 0usize;
    for c in &commits {
        if !c
            .changes
            .iter()
            .any(|x| is_instance(&x.path) || is_class(&x.path))
        {
            continue;
        }
        let (gone, written): (Vec<_>, Vec<_>) = c
            .changes
            .iter()
            .filter(|x| is_class(&x.path))
            .partition(|x| x.status == b'D');
        let mut moved = Opened::new();
        for x in gone {
            moved.extend(held.remove(&x.path).unwrap_or_default());
        }
        for x in written {
            let before = held.remove(&x.path).unwrap_or_default();
            let text = blobs.get(&x.blob).map(String::as_str).unwrap_or_default();
            let now = crate::findings::parse(text)
                .into_iter()
                .filter(crate::findings::Finding::is_open)
                .map(|f| {
                    let opened = before.get(&f.id).or_else(|| moved.get(&f.id));
                    let opened = opened
                        .cloned()
                        .unwrap_or_else(|| (c.sha.clone(), c.ts, frames));
                    (f.id, opened)
                })
                .collect();
            held.insert(x.path.clone(), now);
        }
        frames += 1;
    }
    held.into_iter()
        .flat_map(|(file, records)| {
            records.into_iter().map(move |(id, (sha, ts, first))| {
                let commits = frames - first;
                ((file.clone(), id), Age { sha, ts, commits })
            })
        })
        .collect()
}

/// The node a path's content says it continues, resolved as a `target:` is.
///
/// `yidam rename` writes it. Read from `extra` rather than a field of its own, because
/// nothing but this fold reads it. A revision that did not parse declares nothing.
fn moved_from(path: &str, inst: &crate::parse::CorpusInstance) -> Option<String> {
    let from = inst.extra.get("moved-from")?.as_str()?;
    Some(crate::paths::slash(&resolve_target(Path::new(path), from)))
}

/// For every node present at HEAD, how long `holds` has been true of it, carried across a
/// declared move.
///
/// The questions clock. The compact orphan replay follows the same move rules.
///
/// **A move carries only what was holding.** A node that leaves the tree while the condition
/// holds is kept aside. A node that arrives with `moved-from:` naming it takes that entry,
/// and is then tested like any other: a rename commit that also adds the citation or answers
/// the question ends the age there. The delete and the add may be separate commits. The
/// frames in between still count, because nothing in them cited the node or answered it.
///
/// **A copy does not carry.** If the declared node is still in the tree when the new path
/// arrives, the new path is a second node and dates from its own commit. That is the rule
/// [`super::scope::adding_commits`] applies to a resolution record, for the same reason.
///
/// **Only on arrival.** The declaration is read in the frame where a path first appears.
/// A `moved-from:` left in the file after that says where the node came from and nothing
/// more, so a later node that reuses the old path is not mistaken for it.
///
/// **`holds` is asked of the nodes the commit wrote, and of every node when `ask_all` says
/// so.** After a frame, a present node has an entry exactly when the condition held of it,
/// so a node whose answer has not changed needs nothing done. A fold whose answer can change
/// for a node no commit touched, as a citation can, passes `|_| true` (#2255).
fn age_while(
    walk: &Walk,
    live: &[crate::corpus::Class],
    mut holds: impl FnMut(&Frame<'_>, &str, &str) -> bool,
    mut ask_all: impl FnMut(&Frame<'_>) -> bool,
) -> HashMap<String, Age> {
    // Value is (sha, ts, index of the frame at which the condition began). The index becomes
    // a count once the walk is over and the total is known; it cannot be a count while the
    // walk is running, because the walk does not know how many frames are left.
    let mut since: HashMap<String, (String, i64, usize)> = HashMap::new();
    // Entries whose node has left the tree, kept for an arrival that declares it.
    let mut departed: HashMap<String, (String, i64, usize)> = HashMap::new();
    let mut present: HashSet<String> = HashSet::new();
    let mut frames = 0usize;
    fold(walk, live, |f| {
        // Departures first, so an arrival in the same commit finds the entry it continues.
        for gone in f.removed {
            if present.remove(*gone) {
                if let Some(entry) = since.remove(*gone) {
                    departed.insert(gone.to_string(), entry);
                }
            }
        }
        // An arrival is a path this commit wrote that the last frame did not hold.
        for node in f.changed {
            if present.contains(*node) {
                continue;
            }
            present.insert(node.to_string());
            let Some(from) = f
                .instances
                .get(*node)
                .and_then(|inst| moved_from(node, inst))
                .filter(|p| !f.text.contains_key(p))
            else {
                continue;
            };
            if let Some(entry) = departed.remove(&from) {
                since.insert(node.to_string(), entry);
            }
        }
        let asked: Vec<(&str, &str)> = if ask_all(&f) {
            f.text.iter().map(|(n, c)| (n.as_str(), *c)).collect()
        } else {
            f.changed
                .iter()
                .filter_map(|n| f.text.get_key_value(*n))
                .map(|(n, c)| (n.as_str(), *c))
                .collect()
        };
        for (node, content) in asked {
            if holds(&f, node, content) {
                // Keep the earliest commit at which the condition held.
                if !since.contains_key(node) {
                    since.insert(node.to_string(), (f.sha.to_string(), f.ts, frames));
                }
            } else {
                since.remove(node);
            }
        }
        frames += 1;
    });
    since
        .into_iter()
        .map(|(node, (sha, ts, first))| {
            (
                node,
                Age {
                    sha,
                    ts,
                    // HEAD inclusive: a condition that first held at the last frame has
                    // held for one commit, not zero.
                    commits: frames - first,
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_depth_two_yml_under_corpus_is_an_instance() {
        assert!(is_instance(".yidam/corpus/person/mick.yml"));
        assert!(!is_instance(".yidam/corpus/person.ont.yml"));
        assert!(!is_instance(".yidam/corpus/README.md"));
        assert!(!is_instance(".yidam/corpus/person/ACTIONS.md"));
        // Deeper than the model allows, so not a node.
        // Deeper than a class directory and still a node: this is what the live walk reads,
        // and the two definitions must not disagree about what the corpus holds.
        assert!(is_instance(".yidam/corpus/person/sub/x.yml"));
        assert!(!is_instance("docs/person/x.yml"));
    }

    /// Targets resolve against the declaring file's directory, so `../band/x.yml` from
    /// `person/` and `band/x.yml` name one edge. Divergence here would make the replay
    /// disagree with the check it explains.
    #[test]
    fn targets_resolve_relative_to_the_declaring_node() {
        let t = targets_of(&links_of(
            ".yidam/corpus/person/mick.yml",
            &crate::parse::parse_instance(
                "class: person\nlinks:\n  - target: ../band/napalm.yml\n  - target: ../person.ont.yml\n",
            ),
        ));
        assert!(t.contains(".yidam/corpus/band/napalm.yml"), "{t:?}");
        assert!(t.contains(".yidam/corpus/person.ont.yml"), "{t:?}");
    }

    #[test]
    fn an_unparseable_revision_contributes_no_edges() {
        let inst = crate::parse::parse_instance("\tnot: [valid");
        assert!(links_of(".yidam/corpus/a/b.yml", &inst).is_empty());
    }

    // ── the replay ────────────────────────────────────────────────────────────

    /// Commit at a fixed date so the assertions are about the replay and not the clock.
    fn commit(dir: &Path, day: &str, msg: &str) {
        crate::git::fixture::commit_at(dir, msg, &format!("{day}T00:00:00Z"));
    }

    fn node(dir: &Path, rel: &str, body: &str) {
        let p = dir.join(".yidam/corpus").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    use crate::git::fixture::init;

    fn day(ts: i64) -> String {
        crate::cmd::export::unix_to_iso(ts as u64)
            .split('T')
            .next()
            .unwrap()
            .to_string()
    }

    #[test]
    fn orphan_clock_counts_sources_once_and_handles_targets_that_arrive_later() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        init(root);
        let target = ".yidam/corpus/c/a.yml";
        node(
            root,
            "c/b.yml",
            "links:\n  - target: a.yml\n  - target: ./a.yml\n",
        );
        commit(
            root,
            "2026-01-01",
            "establish: b cites a twice before a arrives",
        );
        node(root, "c/a.yml", "class: c\n");
        commit(root, "2026-01-02", "establish: a arrives already cited");
        assert!(!uncited_age(root).contains_key(target));

        std::fs::remove_file(root.join(".yidam/corpus/c/b.yml")).unwrap();
        node(root, "c/d.yml", "links:\n  - target: a.yml\n");
        commit(root, "2026-01-03", "revise: d replaces both citations");
        assert!(!uncited_age(root).contains_key(target));

        node(root, "c/d.yml", "links: [");
        commit(
            root,
            "2026-01-04",
            "revise: an unreadable revision contributes no edges",
        );
        node(root, "c.ont.yml", "class: c\n");
        commit(root, "2026-01-05", "decide: count a class-only frame");
        let ages = uncited_age(root);
        assert_eq!(ages, reference_uncited_age(root));
        assert_eq!(ages[target].commits, 2);
        assert_eq!(day(ages[target].ts), "2026-01-04");
    }

    /// The whole reason this replays the graph instead of reading each node's age.
    ///
    /// `a` is cited when it is authored and loses its only citation four days later. Node
    /// age would date it from the day it was written and call it four days more neglected
    /// than it is; what a reader wants is the day it stopped being pointed at.
    #[test]
    fn a_node_cited_and_later_orphaned_dates_from_the_orphaning() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        node(
            root,
            "concept/b.yml",
            "class: concept\nlinks:\n  - target: ../concept/a.yml\n",
        );
        commit(root, "2026-01-01", "establish: a, cited by b");

        // b stops pointing at a. Nothing else changes, and a is untouched.
        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-05", "revise: b no longer cites a");

        let since = uncited_age(root);
        assert_eq!(
            since.get(".yidam/corpus/concept/a.yml").map(|a| day(a.ts)),
            Some("2026-01-05".to_string()),
            "dates from the orphaning, not from authorship: {since:?}"
        );
    }

    /// A node nothing ever pointed at dates from the commit that added it — the case where
    /// the replay and node age agree, which on the corpora available today is every case.
    #[test]
    fn a_node_never_cited_dates_from_its_authorship() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-01", "establish: a");
        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-09", "establish: b");

        let since = uncited_age(root);
        assert_eq!(
            since.get(".yidam/corpus/concept/a.yml").map(|a| day(a.ts)),
            Some("2026-01-01".to_string())
        );
        assert_eq!(
            since.get(".yidam/corpus/concept/b.yml").map(|a| day(a.ts)),
            Some("2026-01-09".to_string())
        );
    }

    /// **A move that declares nothing is a new node, however it is made** (#1171). `a` is
    /// moved with `git mv` and `b` by a delete plus add. Both give the same answer: each is
    /// dated from the commit that moved it, and nothing is left at the old paths. See
    /// [`change_stream`] for why path is the identity here. A shape that answered differently
    /// would be the drift-gate defect #1171 was split from. A move that declares its origin
    /// is the next test.
    #[test]
    fn a_node_moved_by_git_mv_and_one_moved_by_delete_plus_add_answer_alike() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-01", "establish: a and b");

        crate::git::fixture::git(
            root,
            &[
                "mv",
                ".yidam/corpus/concept/a.yml",
                ".yidam/corpus/concept/a-moved.yml",
            ],
        );
        std::fs::remove_file(root.join(".yidam/corpus/concept/b.yml")).unwrap();
        node(root, "concept/b-moved.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-09", "revise: move a and b");

        let since = uncited_age(root);
        for moved in ["a-moved", "b-moved"] {
            let age = since.get(&format!(".yidam/corpus/concept/{moved}.yml"));
            assert_eq!(
                age.map(|a| day(a.ts)),
                Some("2026-01-09".into()),
                "{since:?}"
            );
            assert_eq!(age.map(|a| a.commits), Some(1), "{since:?}");
        }
        assert!(
            !since.contains_key(".yidam/corpus/concept/a.yml"),
            "{since:?}"
        );
        assert!(
            !since.contains_key(".yidam/corpus/concept/b.yml"),
            "{since:?}"
        );
    }

    /// `a` and `b` are uncited open questions, written on the 1st and left alone through a
    /// second corpus commit.
    fn two_standing_questions(root: &Path) {
        init(root);
        node(root, "concept/a.yml", ASKING_A);
        node(root, "concept/b.yml", ASKING_B);
        commit(root, "2026-01-01", "open: whether a and b hold");
        node(root, "concept/c.yml", "class: concept\nlabel: C\n");
        commit(root, "2026-01-05", "establish: c");
    }

    const ASKING_A: &str = "class: concept\nlabel: A\ndescription: it is `[open]`\n";
    const ASKING_B: &str = "class: concept\nlabel: B\ndescription: it is `[open]`\n";

    /// Both ages, for one node, as (first day, commits).
    fn both_ages(root: &Path, rel: &str) -> [Option<(String, usize)>; 2] {
        let key = format!(".yidam/corpus/{rel}");
        [uncited_age(root), open_question_age(root)]
            .map(|ages| ages.get(&key).map(|a| (day(a.ts), a.commits)))
    }

    /// **A declared move carries both ages, however it is made** (#1180). `a` is moved with
    /// `git mv`. `b` is deleted and re-added with every line rewritten, so no similarity index
    /// could pair it. Each declares `moved-from:`, and each keeps the count it had: the
    /// rename is not a citation and does not answer the question.
    #[test]
    fn a_declared_move_carries_both_ages_by_git_mv_and_by_a_rewritten_delete_plus_add() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        two_standing_questions(root);

        crate::git::fixture::git(
            root,
            &[
                "mv",
                ".yidam/corpus/concept/a.yml",
                ".yidam/corpus/concept/a-moved.yml",
            ],
        );
        node(
            root,
            "concept/a-moved.yml",
            &format!("{ASKING_A}moved-from: ../concept/a.yml\n"),
        );
        std::fs::remove_file(root.join(".yidam/corpus/concept/b.yml")).unwrap();
        node(
            root,
            "concept/b-moved.yml",
            "moved-from: ../concept/b.yml\nclass: concept\nlabel: Bee, restated\n\
             description: whether the restatement holds is still `[open]`\n",
        );
        commit(root, "2026-01-09", "migrate: a and b");

        for moved in ["concept/a-moved.yml", "concept/b-moved.yml"] {
            assert_eq!(
                both_ages(root, moved),
                [
                    Some(("2026-01-01".into(), 3)),
                    Some(("2026-01-01".into(), 3))
                ],
                "{moved} keeps the date and count it had before the move"
            );
        }
        for old in ["concept/a.yml", "concept/b.yml"] {
            assert_eq!(both_ages(root, old), [None, None], "{old} is gone");
        }
    }

    /// The delete and the add may be separate commits. The commit between them is counted,
    /// because nothing in it cited the node or answered it.
    #[test]
    fn a_declared_move_carries_across_separate_delete_and_add_commits() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        two_standing_questions(root);

        std::fs::remove_file(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        commit(root, "2026-01-09", "revise: a withdrawn");
        node(
            root,
            "concept/a-back.yml",
            &format!("{ASKING_A}moved-from: ../concept/a.yml\n"),
        );
        commit(root, "2026-01-12", "revise: a restored under a new name");

        assert_eq!(
            both_ages(root, "concept/a-back.yml"),
            [
                Some(("2026-01-01".into(), 4)),
                Some(("2026-01-01".into(), 4))
            ]
        );
    }

    /// A copy made while the original is still in the tree is a second node, and dates from
    /// its own commit. The original keeps its age.
    #[test]
    fn a_copy_declaring_a_node_still_present_starts_its_own_age() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        two_standing_questions(root);

        node(
            root,
            "concept/a-copy.yml",
            &format!("{ASKING_A}moved-from: ../concept/a.yml\n"),
        );
        commit(root, "2026-01-09", "establish: a copy of a");

        assert_eq!(
            both_ages(root, "concept/a-copy.yml"),
            [
                Some(("2026-01-09".into(), 1)),
                Some(("2026-01-09".into(), 1))
            ]
        );
        assert_eq!(
            both_ages(root, "concept/a.yml"),
            [
                Some(("2026-01-01".into(), 3)),
                Some(("2026-01-01".into(), 3))
            ]
        );
    }

    /// Each move names only the path it left. One name is enough, because the fold carries
    /// the age forward at every step.
    #[test]
    fn a_chain_of_declared_moves_carries_to_the_end() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        two_standing_questions(root);

        std::fs::remove_file(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        node(
            root,
            "concept/a2.yml",
            &format!("{ASKING_A}moved-from: ../concept/a.yml\n"),
        );
        commit(root, "2026-01-09", "migrate: a → a2");
        std::fs::remove_file(root.join(".yidam/corpus/concept/a2.yml")).unwrap();
        node(
            root,
            "gauge/a3.yml",
            &format!("{ASKING_A}moved-from: ../concept/a2.yml\n"),
        );
        commit(root, "2026-01-12", "migrate: a2 → a3");

        assert_eq!(
            both_ages(root, "gauge/a3.yml"),
            [
                Some(("2026-01-01".into(), 4)),
                Some(("2026-01-01".into(), 4))
            ]
        );
    }

    /// A move carries only what was holding. `a` is moved in the commit that answers it, and
    /// `b` in the commit where something first cites it. Each age ends there: an orphan
    /// renamed so that it could be cited is cited, and no longer an orphan.
    #[test]
    fn a_move_that_answers_or_cites_ends_the_age_it_carried() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        two_standing_questions(root);

        std::fs::remove_file(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        node(
            root,
            "concept/a2.yml",
            "class: concept\nlabel: A\ndescription: it is `[verified]`\n\
             moved-from: ../concept/a.yml\n",
        );
        std::fs::remove_file(root.join(".yidam/corpus/concept/b.yml")).unwrap();
        node(
            root,
            "concept/b2.yml",
            &format!("{ASKING_B}moved-from: ../concept/b.yml\n"),
        );
        node(
            root,
            "concept/c.yml",
            "class: concept\nlabel: C\nlinks:\n  - target: ../concept/b2.yml\n",
        );
        commit(root, "2026-01-09", "migrate: a answered, b cited");

        let [uncited, open] = both_ages(root, "concept/a2.yml");
        assert_eq!(open, None, "a was answered in the commit that moved it");
        assert_eq!(
            uncited,
            Some(("2026-01-01".into(), 3)),
            "a is still uncited"
        );
        let [uncited, open] = both_ages(root, "concept/b2.yml");
        assert_eq!(uncited, None, "b is cited from the commit that moved it");
        assert_eq!(
            open,
            Some(("2026-01-01".into(), 3)),
            "b is still a question"
        );
    }

    // ── declared expectations ─────────────────────────────────────────────────
    //
    // What `replay`'s `by_class` rows are scored against. The contract's promise is that a
    // class which declared nothing carries `"meets_expectation": null` — scoring a class
    // against an expectation it never stated is how a corpus with an unfilled ontology gets
    // reported as failing — and `replay.rs` keeps that promise by one `declared.map(…)`, so
    // a missing entry here is exactly a `null` there.

    /// The fixture's own two classes, with `concept` stripped of its `edges:`.
    ///
    /// One class declaring nothing, one declaring a single `measured-by` edge naming it. The
    /// three cases below differ by `direction` alone, which is the whole of what is at issue.
    fn named_from_the_gauge(
        direction: Option<&str>,
    ) -> BTreeMap<String, Vec<crate::corpus::ClassEdge>> {
        use crate::corpus::ClassEdge;
        BTreeMap::from([
            ("concept".to_string(), Vec::new()),
            (
                "gauge".to_string(),
                vec![ClassEdge {
                    relationship: "measured-by".to_string(),
                    target: "concept".to_string(),
                    direction: direction.map(str::to_string),
                    qualifiers: None,
                    cardinality: None,
                    acyclic: None,
                    description: String::new(),
                }],
            ),
        ])
    }

    /// The shape `replay` hands [`expectations_of`], built from a map the tests can write.
    fn views(
        decls: &BTreeMap<String, Vec<crate::corpus::ClassEdge>>,
    ) -> Vec<crate::corpus::EdgeView<'_>> {
        decls
            .iter()
            .map(|(name, edges)| crate::corpus::EdgeView { name, edges })
            .collect()
    }

    /// #659. `direction: in` on `gauge` says instances of `concept` point at a gauge — it
    /// NAMES `concept` and says nothing whatever about anything pointing at one.
    ///
    /// The reading used to be `edges.iter().any(|e| e.target == name)`, which cannot see the
    /// difference, so a `concept` declaring no edges of its own was read as expecting to be
    /// cited and scored against `uncited == 0` — a class that had declared nothing, judged
    /// against the one state the missing entry exists to represent.
    #[test]
    fn a_class_named_by_an_inbound_declaration_is_not_thereby_pointed_at() {
        let e = expectations_of(&views(&named_from_the_gauge(Some("in"))));
        assert_eq!(e.get("concept"), None, "{e:?}");
        // And the class that did declare is still scored: something points at a gauge.
        assert_eq!(e.get("gauge"), Some(&Expectation::Cited), "{e:?}");
    }

    /// The arm that must keep working, and the reason this is not fixed by deleting the
    /// branch: stated from the other end, the same relationship does point at `concept`.
    #[test]
    fn a_class_another_class_points_at_is_cited_though_it_declares_nothing() {
        let e = expectations_of(&views(&named_from_the_gauge(Some("out"))));
        assert_eq!(e.get("concept"), Some(&Expectation::Cited), "{e:?}");
    }

    /// A declaration with no `direction` names both ends, here as in `source_classes`: it
    /// says a relationship exists without saying which way it runs, and the safe reading of
    /// an ambiguous declaration is the one that does not silence a report. One rule, applied
    /// the same way to both questions — which is the whole of what #659 was about.
    #[test]
    fn a_declaration_with_no_direction_names_both_ends() {
        let e = expectations_of(&views(&named_from_the_gauge(None)));
        assert_eq!(e.get("concept"), Some(&Expectation::Cited), "{e:?}");
    }

    /// **A class file that a commit wrote as it now stands is not parsed again** (#2743): the
    /// frame holds the class the corpus already read. An earlier revision of the file is
    /// parsed from its blob, and so is a file the corpus read as malformed. The frames say the
    /// same thing either way.
    #[test]
    fn the_replay_holds_a_class_the_corpus_already_read_and_parses_an_earlier_one() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        let earlier = "class: gauge\nedges:\n  - relationship: measured-by\n    target: concept\n    direction: in\n";
        let now = "class: gauge\nedges:\n  - relationship: measures\n    target: concept\n    direction: out\n";
        let (concept, broken) = ("class: concept\n", "label: \"unclosed\n");
        node(root, "gauge.ont.yml", earlier);
        node(root, "concept.ont.yml", concept);
        node(root, "broken.ont.yml", broken);
        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        node(root, "gauge/g.yml", "class: gauge\nlinks: []\n");
        commit(root, "2026-01-01", "establish: a gauge and a concept");
        node(root, "gauge.ont.yml", now);
        commit(
            root,
            "2026-01-02",
            "refine: the gauge points at the concept",
        );

        let live: Vec<crate::corpus::Class> =
            [("gauge", now), ("concept", concept), ("broken", broken)]
                .into_iter()
                .map(|(name, text)| {
                    crate::corpus::Class::parse(format!(".yidam/corpus/{name}.ont.yml"), text)
                })
                .collect();
        assert!(live[2].malformed.is_some());

        type Seen = (Vec<(String, bool)>, Vec<String>, String);
        let seen = |live: &[crate::corpus::Class]| {
            let mut frames: Vec<Seen> = Vec::new();
            fold(&Walk::read(root).unwrap(), live, |f| {
                let held = f
                    .classes
                    .iter()
                    .map(|(name, class)| (name.clone(), matches!(class, HeldClass::Live(_))))
                    .collect();
                let mut sources: Vec<String> = f.source_classes.iter().cloned().collect();
                sources.sort();
                let mut expected: Vec<_> = f.expectations.iter().collect();
                expected.sort_by_key(|(name, _)| (*name).clone());
                frames.push((held, sources, format!("{expected:?}")));
            });
            frames
        };
        let (with, without) = (seen(&live), seen(&[]));
        let held = |frame: &Seen| -> Vec<(String, bool)> { frame.0.clone() };
        let named = |a: bool, b: bool, c: bool| {
            vec![
                ("broken".to_string(), a),
                ("concept".to_string(), b),
                ("gauge".to_string(), c),
            ]
        };
        assert_eq!(held(&with[0]), named(false, true, false));
        assert_eq!(held(&with[1]), named(false, true, true));
        assert_eq!(held(&without[1]), named(false, false, false));
        assert_eq!(with.len(), 2);
        for (a, b) in with.iter().zip(&without) {
            assert_eq!((&a.1, &a.2), (&b.1, &b.2));
        }
        assert!(with[0].1.is_empty(), "the gauge said `in` at first");
        assert_eq!(with[1].1, ["gauge"]);
        assert_eq!(uncited_age(root), reference_uncited_age(root));
    }

    /// The same case through the walk that computes it, on class blobs read out of git —
    /// `replay`'s own path, and the one `by_class` is built from.
    #[test]
    fn a_class_declaring_nothing_is_scored_against_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        // The fixture's own shape, minus concept's edges: `direction: in` is not
        // hypothetical, and `.yidam/corpus/concept.ont.yml` uses it.
        node(
            root,
            "gauge.ont.yml",
            "class: gauge\nedges:\n  - relationship: measured-by\n    target: concept\n    direction: in\n",
        );
        node(root, "concept.ont.yml", "class: concept\n");
        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        node(root, "gauge/g.yml", "class: gauge\nlinks: []\n");
        commit(
            root,
            "2026-01-01",
            "establish: concept named from the gauge's end",
        );

        let mut seen: Option<HashMap<String, Expectation>> = None;
        replay(root, |f| seen = Some(f.expectations.clone())).unwrap();
        let e = seen.expect("the replay visited the commit");
        assert_eq!(e.get("concept"), None, "{e:?}");
        assert_eq!(e.get("gauge"), Some(&Expectation::Cited), "{e:?}");
    }

    // ── open questions ────────────────────────────────────────────────────────

    /// The reason this replays instead of reading the node's age.
    ///
    /// `a` is written on the 1st and does not become a question until the 9th. Node age
    /// would report eight days of unanswered question that nobody had yet asked.
    #[test]
    fn a_question_dates_from_when_it_became_one_and_not_from_authorship() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlabel: A\n");
        commit(root, "2026-01-01", "establish: a, answering nothing");

        node(
            root,
            "concept/a.yml",
            "class: concept\nlabel: A\ndescription: whether it holds is `[open]`\n",
        );
        commit(root, "2026-01-09", "open: whether a holds");

        let since = open_question_age(root);
        let age = since
            .get(".yidam/corpus/concept/a.yml")
            .expect("a is an open question at HEAD");
        assert_eq!(day(age.ts), "2026-01-09", "{since:?}");
        assert_eq!(age.commits, 1, "one corpus commit, HEAD inclusive");
    }

    /// A node wholly unanswerable owes nothing, and its age starts when it next owes
    /// something (RFC-0061). Dated from the first open claim, the new `[open]` would be
    /// overdue the commit it was written.
    #[test]
    fn an_owed_question_dates_from_when_it_became_owed_not_from_its_terminal_claim() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        let sealed =
            "class: concept\nlabel: A\ndescription: it is `[open — unanswerable: superseded]`\n";
        node(root, "concept/a.yml", sealed);
        commit(root, "2026-01-01", "open: a, superseded");
        assert!(
            !open_question_age(root).contains_key(".yidam/corpus/concept/a.yml"),
            "a wholly terminal node owes nothing and carries no age"
        );

        node(
            root,
            "concept/a.yml",
            "class: concept\nlabel: A\ndescription: it is `[open — unanswerable: superseded]`, and when is `[open]`\n",
        );
        commit(root, "2026-02-01", "open: when a holds");

        let since = open_question_age(root);
        let age = since
            .get(".yidam/corpus/concept/a.yml")
            .expect("a owes a question at HEAD");
        assert_eq!(day(age.ts), "2026-02-01", "{since:?}");
        assert_eq!(age.commits, 1, "{since:?}");
    }

    /// An open edge is a question the node's file owes, so it is aged like a node one.
    #[test]
    fn an_open_edge_is_aged() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/b.yml", "class: concept\nlabel: B\n");
        node(
            root,
            "concept/a.yml",
            "class: concept\nlabel: A\nlinks:\n  - target: b.yml\n    relationship: requires\n    claim_tag: open\n",
        );
        commit(root, "2026-01-01", "open: whether a requires b");

        let since = open_question_age(root);
        assert_eq!(
            since.get(".yidam/corpus/concept/a.yml").map(|a| day(a.ts)),
            Some("2026-01-01".to_string()),
            "{since:?}"
        );
    }

    /// Each record in a class file is dated alone, counts the commits a node's question counts,
    /// starts again when it comes back, and is carried by a move.
    #[test]
    fn a_record_in_a_class_file_is_aged_by_itself() {
        use crate::findings::{add, Finding};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        const WELL: &str = ".yidam/corpus/well.ont.yml";
        let [first, second] = ["one", "two"].map(|d| Finding::open("x", d, ""));
        let age = |file: &str, f: &Finding| {
            class_question_age(root)
                .get(&(file.to_string(), f.id.clone()))
                .map(|a| (day(a.ts), a.commits))
        };

        let bare = "class: well\n";
        let one = add(bare, &first).unwrap();
        node(root, "well.ont.yml", bare);
        commit(root, "2026-01-01", "genesis: well");
        node(root, "well.ont.yml", &one);
        commit(root, "2026-01-02", "open: one");
        node(root, "well/a.yml", "class: well\n");
        commit(root, "2026-01-03", "establish: a");
        node(root, "well.ont.yml", &add(&one, &second).unwrap());
        commit(root, "2026-01-04", "open: two");
        std::fs::write(root.join("README.md"), "no corpus file\n").unwrap();
        commit(root, "2026-01-05", "chore: readme");
        assert_eq!(age(WELL, &first), Some(("2026-01-02".into(), 3)));
        assert_eq!(age(WELL, &second), Some(("2026-01-04".into(), 1)));

        node(root, "well.ont.yml", &add(bare, &second).unwrap());
        commit(root, "2026-01-06", "close: one");
        assert_eq!(age(WELL, &first), None);
        node(
            root,
            "well.ont.yml",
            &add(&add(bare, &second).unwrap(), &first).unwrap(),
        );
        commit(root, "2026-01-07", "open: one, again");
        assert_eq!(age(WELL, &first), Some(("2026-01-07".into(), 1)));
        assert_eq!(age(WELL, &second), Some(("2026-01-04".into(), 3)));

        std::fs::rename(root.join(WELL), root.join(".yidam/corpus/bore.ont.yml")).unwrap();
        commit(root, "2026-01-08", "migrate: well to bore");
        assert_eq!(age(WELL, &second), None);
        assert_eq!(
            age(".yidam/corpus/bore.ont.yml", &second),
            Some(("2026-01-04".into(), 4))
        );
    }

    /// A question answered and later reopened is a new question.
    ///
    /// Carrying the original date would report a corpus as having ignored for months
    /// something it in fact resolved and then reconsidered — which is the opposite of what
    /// happened, and in the unflattering direction.
    #[test]
    fn a_reopened_question_dates_from_the_reopening() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        let asking = "class: concept\nlabel: A\ndescription: it is `[open]`\n";
        let settled = "class: concept\nlabel: A\ndescription: it is `[verified]`\n";

        node(root, "concept/a.yml", asking);
        commit(root, "2026-01-01", "open: whether a holds");
        node(root, "concept/a.yml", settled);
        commit(root, "2026-02-01", "close: a holds");
        node(root, "concept/a.yml", asking);
        commit(root, "2026-03-01", "open: a, reconsidered");

        let since = open_question_age(root);
        assert_eq!(
            since.get(".yidam/corpus/concept/a.yml").map(|a| day(a.ts)),
            Some("2026-03-01".to_string()),
            "{since:?}"
        );
    }

    /// An answered question carries no age at all.
    #[test]
    fn an_answered_question_is_not_in_the_map() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(
            root,
            "concept/a.yml",
            "class: concept\nlabel: A\ndescription: it is `[open]`\n",
        );
        commit(root, "2026-01-01", "open: whether a holds");
        node(
            root,
            "concept/a.yml",
            "class: concept\nlabel: A\ndescription: it is `[verified]`\n",
        );
        commit(root, "2026-02-01", "close: a holds");

        assert!(
            !open_question_age(root).contains_key(".yidam/corpus/concept/a.yml"),
            "a is answered and must carry no age"
        );
    }

    /// The ontology is read at the commit, not at HEAD.
    ///
    /// `lead` gains a `type: claim` property in February. The node's `claim_tag: open` was
    /// sitting in a property that carried no tag until then, so the question begins in
    /// February — not in January, when a reading through today's ontology would place it.
    /// Getting this wrong ages every structurally-tagged question to the day its class was
    /// written, which is the direction that manufactures overdue findings.
    #[test]
    fn a_structural_tag_dates_from_when_its_class_declared_the_property() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        let untyped = "class: lead\nproperties:\n  - name: claim_tag\n    type: string\n";
        let typed = "class: lead\nproperties:\n  - name: claim_tag\n    type: claim\n";

        std::fs::create_dir_all(root.join(".yidam/corpus")).unwrap();
        std::fs::write(root.join(".yidam/corpus/lead.ont.yml"), untyped).unwrap();
        node(
            root,
            "lead/x.yml",
            "class: lead\nlabel: X\nproperties:\n  claim_tag: open\n",
        );
        commit(root, "2026-01-01", "establish: x under an untyped lead");

        std::fs::write(root.join(".yidam/corpus/lead.ont.yml"), typed).unwrap();
        commit(root, "2026-02-01", "revise: lead's claim_tag carries a tag");

        let since = open_question_age(root);
        assert_eq!(
            since.get(".yidam/corpus/lead/x.yml").map(|a| day(a.ts)),
            Some("2026-02-01".to_string()),
            "read through today's ontology this would say 2026-01-01: {since:?}"
        );
    }

    /// The other direction, on a node no commit touched after the first.
    ///
    /// `lead` stops typing `claim_tag` as a claim in February and types it again in March.
    /// The node's bytes never change, so an answer carried on the bytes alone would keep the
    /// January date through both.
    #[test]
    fn a_class_that_drops_the_property_ends_the_age_of_a_node_nobody_touched() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        let untyped = "class: lead\nproperties:\n  - name: claim_tag\n    type: string\n";
        let typed = "class: lead\nproperties:\n  - name: claim_tag\n    type: claim\n";
        let key = ".yidam/corpus/lead/x.yml";

        std::fs::create_dir_all(root.join(".yidam/corpus")).unwrap();
        std::fs::write(root.join(".yidam/corpus/lead.ont.yml"), typed).unwrap();
        node(
            root,
            "lead/x.yml",
            "class: lead\nlabel: X\nproperties:\n  claim_tag: open\n",
        );
        commit(root, "2026-01-01", "establish: x under a typed lead");
        assert!(open_question_age(root).contains_key(key));

        std::fs::write(root.join(".yidam/corpus/lead.ont.yml"), untyped).unwrap();
        commit(root, "2026-02-01", "revise: lead's claim_tag is a string");
        let since = open_question_age(root);
        assert!(
            !since.contains_key(key),
            "the property carries no tag now, so x owes nothing: {since:?}"
        );

        std::fs::write(root.join(".yidam/corpus/lead.ont.yml"), typed).unwrap();
        commit(
            root,
            "2026-03-01",
            "revise: lead's claim_tag carries a tag again",
        );
        let since = open_question_age(root);
        assert_eq!(
            since.get(key).map(|a| (day(a.ts), a.commits)),
            Some(("2026-03-01".to_string(), 1)),
            "{since:?}"
        );
    }

    /// The fold parses a node once per revision, not once per frame (#2208).
    ///
    /// Six questions, then eight commits that each rewrite the first. That is fourteen
    /// instance revisions over nine frames. Parsing every live node in every frame is
    /// fifty-four reads. The count is asserted because a timing cannot be pinned.
    #[test]
    fn a_node_is_parsed_once_per_revision_and_not_once_per_frame() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        const NODES: usize = 6;
        const REWRITES: usize = 8;
        for i in 0..NODES {
            node(
                root,
                &format!("concept/n{i}.yml"),
                &format!("class: concept\nlabel: N{i}\ndescription: it is `[open]`\n"),
            );
        }
        commit(root, "2026-01-01", "open: six questions");
        for r in 0..REWRITES {
            node(
                root,
                "concept/n0.yml",
                &format!("class: concept\nlabel: N0\ndescription: draft {r} is `[open]`\n"),
            );
            commit(
                root,
                &format!("2026-02-{:02}", r + 1),
                "revise: n0, still open",
            );
        }

        READS.with(|n| n.set(0));
        let since = open_question_age(root);
        let reads = READS.with(std::cell::Cell::get);
        assert_eq!(
            reads,
            NODES + REWRITES,
            "one read per instance revision; per frame it is {}",
            NODES * (REWRITES + 1)
        );

        // The carried answers are the answers. A rewrite that leaves the node open does not
        // restart it, and a node nobody rewrote has aged through every frame.
        for i in 0..NODES {
            let key = format!(".yidam/corpus/concept/n{i}.yml");
            assert_eq!(
                since.get(&key).map(|a| (day(a.ts), a.commits)),
                Some(("2026-01-01".to_string(), REWRITES + 1)),
                "{key}: {since:?}"
            );
        }
    }

    /// A path that leaves and comes back is read again, though its bytes are the same.
    ///
    /// The carried answer belongs to a node while it stands. The returning node is a new one
    /// and dates from its own commit.
    #[test]
    fn a_question_deleted_and_written_again_dates_from_its_return() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        let asking = "class: concept\nlabel: A\ndescription: it is `[open]`\n";
        node(root, "concept/b.yml", "class: concept\nlabel: B\n");
        node(root, "concept/a.yml", asking);
        commit(root, "2026-01-01", "open: whether a holds");
        std::fs::remove_file(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        commit(root, "2026-02-01", "withdraw: a");
        node(root, "concept/a.yml", asking);
        commit(root, "2026-03-01", "open: a, again");

        let since = open_question_age(root);
        assert_eq!(
            since
                .get(".yidam/corpus/concept/a.yml")
                .map(|a| (day(a.ts), a.commits)),
            Some(("2026-03-01".to_string(), 1)),
            "{since:?}"
        );
    }

    /// A citation that comes back clears the clock. Otherwise a node orphaned briefly and
    /// then wired up would keep reporting the old date forever.
    #[test]
    fn a_restored_citation_clears_the_date() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-01", "establish: a and b, neither citing");

        node(
            root,
            "concept/b.yml",
            "class: concept\nlinks:\n  - target: ../concept/a.yml\n",
        );
        commit(root, "2026-01-06", "revise: b cites a");

        let since = uncited_age(root);
        assert!(
            !since.contains_key(".yidam/corpus/concept/a.yml"),
            "a is cited now and must carry no date: {since:?}"
        );
        assert!(
            since.contains_key(".yidam/corpus/concept/b.yml"),
            "b still has nothing pointing at it"
        );
    }

    /// A deleted node leaves no date behind. It is not an orphan; it is gone.
    #[test]
    fn a_deleted_node_is_forgotten() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-01", "establish: a");
        std::fs::remove_file(root.join(".yidam/corpus/concept/a.yml")).unwrap();
        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-03", "withdraw: a; establish: b");

        let since = uncited_age(root);
        assert!(
            !since.contains_key(".yidam/corpus/concept/a.yml"),
            "{since:?}"
        );
        assert!(since.contains_key(".yidam/corpus/concept/b.yml"));
    }

    // ── residence time ────────────────────────────────────────────────────────

    /// The count is what the date cannot say. Three nodes orphaned on the same day, at
    /// different points in the history, are indistinguishable by date and ordered by this.
    #[test]
    fn the_commit_count_separates_findings_the_date_cannot() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/hub.yml", "class: concept\nlinks: []\n");
        node(root, "concept/old.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-01", "establish: hub and old");
        for i in 1..=3 {
            node(
                root,
                &format!("concept/f{i}.yml"),
                "class: concept\nlinks: []\n",
            );
            commit(root, "2026-01-01", &format!("scope: filler {i}"));
        }

        let ages = uncited_age(root);
        let commits = |n: &str| {
            ages.get(&format!(".yidam/corpus/concept/{n}.yml"))
                .unwrap()
                .commits
        };

        // Every one of them is uncited "since 2026-01-01" — the date is the same for all
        // five and orders none of them.
        assert_eq!(
            ages.values()
                .map(|a| day(a.ts))
                .collect::<std::collections::HashSet<_>>(),
            std::collections::HashSet::from(["2026-01-01".to_string()])
        );
        // Four frames: the genesis and three fillers.
        assert_eq!(commits("old"), 4, "present since the first frame");
        assert_eq!(commits("f1"), 3);
        assert_eq!(commits("f3"), 1, "arrived at HEAD — one commit, not zero");
    }

    /// A commit that did not touch the corpus is not evidence that a finding survived
    /// anything, and counting it would inflate every age in a repository that also holds
    /// code — which is every repository bootstrapped in existing-repo mode.
    #[test]
    fn commits_that_miss_the_corpus_do_not_age_a_finding() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-01", "establish: a");
        for i in 1..=5 {
            std::fs::write(root.join(format!("src{i}.rs")), "fn main() {}\n").unwrap();
            commit(root, "2026-01-02", &format!("build: unrelated {i}"));
        }

        let ages = uncited_age(root);
        assert_eq!(
            ages[".yidam/corpus/concept/a.yml"].commits, 1,
            "five commits landed and none of them could have cited anything"
        );
    }

    /// The clock restarts, rather than pausing, when a citation comes back and goes away
    /// again. Otherwise a node briefly wired up would keep reporting its original age.
    #[test]
    fn a_restored_and_relost_citation_restarts_the_count() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-01", "establish: a and b");
        commit_touching(root, "2026-01-02", "scope: a widening pass");

        // b cites a, then stops.
        node(
            root,
            "concept/b.yml",
            "class: concept\nlinks:\n  - target: ../concept/a.yml\n",
        );
        commit(root, "2026-01-03", "revise: b cites a");
        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-04", "revise: b no longer cites a");

        let ages = uncited_age(root);
        let a = &ages[".yidam/corpus/concept/a.yml"];
        assert_eq!(day(a.ts), "2026-01-04", "dates from the second orphaning");
        assert_eq!(a.commits, 1, "and counts from it too, not from the first");
    }

    /// A touch that changes nothing about citation still advances the count: the corpus was
    /// worked on and this node was not linked.
    fn commit_touching(dir: &Path, day: &str, msg: &str) {
        node(
            dir,
            "concept/filler.yml",
            &format!("class: concept\nlabel: {msg}\nlinks: []\n"),
        );
        commit(dir, day, msg);
    }

    /// The sha is not decoration: it is the commit a reader runs `git show` on to see what
    /// removed the last edge. Asserted against `git rev-parse` rather than pinned in a
    /// golden, where forty opaque characters would match any other forty.
    #[test]
    fn the_dated_commit_is_the_one_that_orphaned_the_node() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);

        node(root, "concept/a.yml", "class: concept\nlinks: []\n");
        node(
            root,
            "concept/b.yml",
            "class: concept\nlinks:\n  - target: ../concept/a.yml\n",
        );
        commit(root, "2026-01-01", "establish: a, cited by b");

        node(root, "concept/b.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-05", "revise: b no longer cites a");
        let orphaning = rev_parse(root, "HEAD");

        // A later commit that touches the corpus without changing what points at `a`.
        node(root, "concept/c.yml", "class: concept\nlinks: []\n");
        commit(root, "2026-01-07", "establish: c");

        let ages = uncited_age(root);
        let a = &ages[".yidam/corpus/concept/a.yml"];
        assert_eq!(a.sha, orphaning, "the commit that severed the last edge");
        assert_ne!(
            a.sha,
            rev_parse(root, "HEAD"),
            "not simply the newest commit"
        );
        assert_eq!(a.commits, 2, "the orphaning and the commit after it");
    }

    fn rev_parse(dir: &Path, rev: &str) -> String {
        crate::git::fixture::git_out(dir, &["rev-parse", rev])
    }

    /// The fold as it stood before #2255, kept as the answer the fast one is held to.
    ///
    /// Every live node is asked in every frame, each reader parses the text for itself, and
    /// nothing is carried from one frame to the next. Slow, and plainly the definition.
    fn reference_age(
        root: &Path,
        mut holds: impl FnMut(&Frame<'_>, &String, &str) -> bool,
    ) -> HashMap<String, Age> {
        fn moved_from_text(path: &str, content: &str) -> Option<String> {
            let inst: crate::parse::CorpusInstance = yidam_core::yaml::from_str(content).ok()?;
            let from = inst.extra.get("moved-from")?.as_str()?;
            Some(crate::paths::slash(&resolve_target(Path::new(path), from)))
        }
        let mut since: HashMap<String, (String, i64, usize)> = HashMap::new();
        let mut departed: HashMap<String, (String, i64, usize)> = HashMap::new();
        let mut present: HashSet<String> = HashSet::new();
        let mut frames = 0usize;
        replay(root, |f| {
            for gone in present.iter().filter(|n| !f.text.contains_key(*n)) {
                if let Some(entry) = since.remove(gone) {
                    departed.insert(gone.clone(), entry);
                }
            }
            for (node, content) in f.text {
                if present.contains(node) {
                    continue;
                }
                let Some(from) = moved_from_text(node, content).filter(|p| !f.text.contains_key(p))
                else {
                    continue;
                };
                if let Some(entry) = departed.remove(&from) {
                    since.insert(node.clone(), entry);
                }
            }
            for (node, content) in f.text {
                if holds(&f, node, content) {
                    since
                        .entry(node.clone())
                        .or_insert((f.sha.to_string(), f.ts, frames));
                } else {
                    since.remove(node);
                }
            }
            present = f.text.keys().cloned().collect();
            frames += 1;
        })
        .unwrap();
        since
            .into_iter()
            .map(|(node, (sha, ts, first))| {
                let commits = frames - first;
                (node, Age { sha, ts, commits })
            })
            .collect()
    }

    /// [`open_question_age`] by [`reference_age`]: the whole predicate, read from the text
    /// in every frame, with no shortcut for a text that cannot owe.
    fn reference_open_question_age(root: &Path) -> HashMap<String, Age> {
        reference_age(root, |f, node, content| {
            let (inst, _): (crate::parse::CorpusInstance, _) =
                crate::corpus::parse_or_default(content);
            let label = inst.label.unwrap_or_default();
            let class = inst.class.unwrap_or_else(|| class_of(node));
            let fields = f.claim_fields.for_class(&class);
            crate::claims::open_claim_state(&crate::claims::open_claims(&label, content, fields))
                == crate::claims::OpenClaimState::Open
                || crate::claims::edge_claims(content)
                    .iter()
                    .any(|c| c.standing == "open" && c.unanswerable.is_none())
        })
    }

    /// [`uncited_age`] by [`reference_age`], with "cited" read off every node's targets.
    fn reference_uncited_age(root: &Path) -> HashMap<String, Age> {
        reference_age(root, |f, node, _| {
            !f.out.values().any(|targets| targets.contains(node))
        })
    }

    /// The bodies a history is written from: every route to an owed question, and texts
    /// that owe nothing with and without the word `open` in them.
    fn body(class: &str, label: &str, kind: usize, cites: &str) -> String {
        let links = format!("links:\n  - target: ../{cites}\n    relationship: requires\n");
        let rest = match kind % 10 {
            0 => "description: settled `[verified]`\n".to_string(),
            1 => "description: whether it holds is `[open]`\n".to_string(),
            2 => "description: it is `[open — unanswerable: superseded]`\n".to_string(),
            3 => format!("{links}    claim_tag: open\n"),
            4 => "properties:\n  claim_tag: open\n".to_string(),
            // Owes only through the escape: the prose scan sees no tag, the parse does.
            5 => "properties:\n  claim_tag: \"\\x6fpen\"\n".to_string(),
            // A finding with no `standing:` is open, and the text never says so.
            6 => "yidam:\n  findings:\n    - id: abc123\n      check: x\n      detail: y\n"
                .to_string(),
            7 => "description: an opened and reopening matter, `[verified]`\n".to_string(),
            8 => format!("{links}    claim_tag: verified\n"),
            _ => return format!("class: {class}\nlabel: '?does {label} hold'\n"),
        };
        format!("class: {class}\nlabel: {label}\n{rest}")
    }

    const UNTYPED: &str = "class: lead\nproperties:\n  - name: claim_tag\n    type: string\n";
    const TYPED: &str = "class: lead\nproperties:\n  - name: claim_tag\n    type: claim\n";

    /// Both ages, fast and reference, over a history a seed writes.
    ///
    /// Nodes in two classes are written, rewritten, deleted, written again at a path that
    /// was used before, and moved with `moved-from:` in one commit or across two. `lead`
    /// types its `claim_tag` as a claim and stops, so a node nobody wrote opens and closes.
    fn assert_ages_match_the_reference(seed: u64, commits: usize) {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        let mut state = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut next = |n: usize| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 33) as usize) % n
        };
        let corpus = root.join(".yidam/corpus");
        node(root, "concept.ont.yml", "class: concept\n");
        node(root, "lead.ont.yml", TYPED);
        let mut typed = true;
        let mut live: Vec<String> = Vec::new();
        let mut gone: Vec<String> = Vec::new();
        let mut fresh = 0usize;
        for i in 0..commits {
            for _ in 0..=next(3) {
                let op = if live.len() < 3 { 0 } else { next(10) };
                match op {
                    // Write a new node, or one at a path a deleted node used.
                    0 | 1 => {
                        let rel = if op == 1 && !gone.is_empty() {
                            gone.remove(next(gone.len()))
                        } else {
                            fresh += 1;
                            let class = ["concept", "lead"][next(2)];
                            format!("{class}/n{fresh}.yml")
                        };
                        if live.contains(&rel) {
                            continue;
                        }
                        let class = rel.split('/').next().unwrap_or_default().to_string();
                        let cites = live
                            .get(next(live.len().max(1)))
                            .cloned()
                            .unwrap_or_default();
                        node(root, &rel, &body(&class, &rel, next(10), &cites));
                        live.push(rel);
                    }
                    // Rewrite a node in place.
                    2..=5 => {
                        let rel = live[next(live.len())].clone();
                        let class = rel.split('/').next().unwrap_or_default().to_string();
                        let cites = live[next(live.len())].clone();
                        node(root, &rel, &body(&class, &rel, next(10), &cites));
                    }
                    // Delete one.
                    6 => {
                        let rel = live.remove(next(live.len()));
                        std::fs::remove_file(corpus.join(&rel)).unwrap();
                        gone.push(rel);
                    }
                    // Move one, declaring where it came from, keeping its text or not.
                    7 | 8 => {
                        let rel = live.remove(next(live.len()));
                        let old = std::fs::read_to_string(corpus.join(&rel)).unwrap();
                        std::fs::remove_file(corpus.join(&rel)).unwrap();
                        let class = rel.split('/').next().unwrap_or_default().to_string();
                        fresh += 1;
                        let to = format!("{class}/m{fresh}.yml");
                        let kept = if next(2) == 0 {
                            old
                        } else {
                            body(&class, &to, next(10), &rel)
                        };
                        if op == 8 {
                            commit(
                                root,
                                &format!("2025-{:02}-{:02}", 1 + i / 28, 1 + i % 28),
                                "withdraw",
                            );
                        }
                        node(root, &to, &format!("{kept}moved-from: ../{rel}\n"));
                        live.push(to);
                        gone.push(rel);
                    }
                    // Type the claim field, or stop typing it.
                    _ => {
                        typed = !typed;
                        node(root, "lead.ont.yml", if typed { TYPED } else { UNTYPED });
                    }
                }
            }
            commit(
                root,
                &format!("2026-{:02}-{:02}", 1 + i / 28, 1 + i % 28),
                "revise",
            );
        }

        let slow = reference_open_question_age(root);
        assert!(
            !slow.is_empty(),
            "seed {seed}: a history with no question tests nothing"
        );
        assert_eq!(
            open_question_age(root),
            slow,
            "seed {seed}: open_question_age"
        );
        assert_eq!(
            uncited_age(root),
            reference_uncited_age(root),
            "seed {seed}: uncited_age"
        );
    }

    /// The faster fold gives the slow fold's answer, age for age (#2255).
    ///
    /// The replay parses a revision once, the fold asks only what a commit could have
    /// changed, and [`crate::claims::owes`] answers a text with no question in it unread.
    /// Each is an argument that the answer did not move. This is the check that it did not,
    /// over histories that open, answer, reopen, edit, delete, reuse and move questions.
    #[test]
    fn the_fast_fold_gives_the_reference_answer() {
        for seed in 0..4 {
            assert_ages_match_the_reference(seed, 24);
        }
    }

    /// The same, over one history written out by hand, so each named case is in it whatever
    /// a seed happens to draw.
    #[test]
    fn a_scripted_history_gives_the_reference_answer() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        let corpus = root.join(".yidam/corpus");
        node(root, "concept.ont.yml", "class: concept\n");
        node(root, "lead.ont.yml", TYPED);
        node(
            root,
            "concept/b.yml",
            &body("concept", "B", 0, "concept/a.yml"),
        );
        for (n, kind) in [("a", 1), ("c", 1), ("d", 1), ("e", 9), ("f", 3), ("g", 6)] {
            node(
                root,
                &format!("concept/{n}.yml"),
                &body("concept", n, kind, "concept/b.yml"),
            );
        }
        node(root, "lead/x.yml", &body("lead", "X", 4, "concept/b.yml"));
        node(root, "lead/y.yml", &body("lead", "Y", 5, "concept/b.yml"));
        commit(root, "2026-01-01", "open: questions");
        // Answered, and edited while still open.
        node(
            root,
            "concept/c.yml",
            &body("concept", "C", 0, "concept/b.yml"),
        );
        node(
            root,
            "concept/d.yml",
            &body("concept", "D", 7, "concept/b.yml"),
        );
        node(
            root,
            "concept/a.yml",
            "class: concept\nlabel: A\ndescription: still `[open]`, restated\n",
        );
        commit(root, "2026-02-01", "answer: c; revise: a, d");
        // Reopened; and moved, declaring it.
        node(
            root,
            "concept/c.yml",
            &body("concept", "C", 1, "concept/b.yml"),
        );
        let a = std::fs::read_to_string(corpus.join("concept/a.yml")).unwrap();
        std::fs::remove_file(corpus.join("concept/a.yml")).unwrap();
        node(
            root,
            "concept/a2.yml",
            &format!("{a}moved-from: ../concept/a.yml\n"),
        );
        commit(root, "2026-03-01", "reopen: c; rename: a");
        // The ontology stops typing the claim, then types it again.
        node(root, "lead.ont.yml", UNTYPED);
        commit(root, "2026-04-01", "revise: lead");
        node(root, "lead.ont.yml", TYPED);
        commit(root, "2026-05-01", "revise: lead, again");

        let fast = open_question_age(root);
        for key in [
            "concept/a2.yml",
            "concept/c.yml",
            "concept/e.yml",
            "concept/g.yml",
            "lead/y.yml",
        ] {
            assert!(
                fast.contains_key(&format!(".yidam/corpus/{key}")),
                "{key}: {fast:?}"
            );
        }
        assert_eq!(
            fast[".yidam/corpus/concept/a2.yml"].commits, 5,
            "carried across the move"
        );
        assert_eq!(fast, reference_open_question_age(root));
        assert_eq!(uncited_age(root), reference_uncited_age(root));
    }

    /// `cat-file` reads one request to a line, so a path that holds a newline is not asked for.
    /// Asked for, it would shift each later answer onto the wrong path.
    #[cfg(unix)]
    #[test]
    fn a_path_holding_a_newline_is_absent_and_shifts_no_other() {
        use crate::git::fixture::{commit, init, write};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        for (path, text) in [("a\nb.yml", "odd"), ("c.yml", "c"), ("d.yml", "d")] {
            write(root, path, text);
        }
        commit(root, "genesis: three files");
        let asked = ["a\nb.yml", "c.yml", "d.yml"].map(|p| format!("HEAD:{p}"));
        let read = read_blobs(root, &asked);
        assert_eq!(read.len(), 2, "{read:?}");
        assert_eq!((&*read["HEAD:c.yml"], &*read["HEAD:d.yml"]), ("c", "d"));
    }
}
