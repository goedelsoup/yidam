use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::cmd::lint::unread::{phase_refs, said};
use crate::cmd::phase::record::{self, Record};

/// One row of the `yidam phases` table: an inquiry ref backed by a `ma/*`, `rigpa/*` or
/// `phase/*` branch.
///
/// `phase/*` was absent from both this table and the status count until the namespace was
/// typed — see [`crate::git::RefKind`]. A table that lists settled evolutions beside standing
/// positions and calls the lot "active phases" is why `state` is a column rather than a
/// filter: every ref is shown, and each says what it is.
#[derive(serde::Serialize)]
pub(crate) struct PhaseRow {
    pub name: String,
    /// One of [`crate::git::REF_STATES`], decided by [`state_of`] from two ranked sources.
    pub state: String,
    /// The type declared at `yidam phase start`, where the ref carries a phase record.
    /// `None` for every phase opened by hand and for every phase that predates the record —
    /// which is all of them in every repository today, and forever in the eighteen A0
    /// measured. A column that filled this in from somewhere would be inventing it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    /// Which evidence decided `state`: `record` or `ref`. Reported rather than left implicit,
    /// because the two answer different questions and a reader comparing rows needs to know
    /// which they are reading — an inferred `active` is *this ref has not landed*, and a
    /// recorded one is *this phase's plan completed*.
    pub source: &'static str,
    /// Whether the record left the baseline to be assumed, so that `main` or `master` stands in
    /// for it here (#2895). `None` where that is no question: a ref that is not `phase/*`, one
    /// that carries no phase record, and a repository with no `main` or `master` to assume.
    ///
    /// `phase settle` refuses to assume it where the repository has more than one baseline. A
    /// table refuses nothing, so it says that it assumed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline_assumed: Option<bool>,
    /// The baseline this row was compared with, for the text to name.
    #[serde(skip)]
    pub baseline: Option<String>,
    /// Whether `phase settle` asks for the baseline, where [`Self::baseline_assumed`]. With no
    /// position in the repository it takes `main` as this table does.
    #[serde(skip)]
    pub settle_asks: bool,
    pub ref_name: String,
    pub owner: String,
    pub started: String,
    pub commits: usize,
}

impl PhaseRow {
    /// Whether this row is bounded work that has not landed.
    ///
    /// **The predicate, and the reason it is one rather than a comparison at each call site.**
    /// `cmd/cycle.rs` and `cmd/due.rs` both filtered on `state == "active"`, which was the
    /// whole of "in flight" while `active` was the only unsettled state a row could carry.
    /// Adding `interrupted` would have made both of them silently drop the phases most in
    /// need of reporting — a run that stopped partway is more in flight than one nobody
    /// touched today, and `due`'s phase clock exists to ask how long that has been true.
    pub fn is_in_flight(&self) -> bool {
        matches!(self.state.as_str(), "active" | "interrupted")
    }
}

/// What a ref is, from the two sources RFC-0028 §3 ranks rather than collapses.
///
/// > `RefKind` answers *what is this ref*; the run record answers *what happened in this run*.
/// > Collapsing them recreates #272's actual defect — two surfaces free to disagree — one
/// > level up.
///
/// So: **one classifier, two evidence sources, ranked.** `ref_state` is asked first and its
/// answer stands wherever it is about the baseline — `position`, `settled`, `rewritten`. Those
/// are facts a record cannot hold: a record is committed on the phase's own branch, strictly
/// before the merge that settles it, so it could only claim settlement by predicting one.
///
/// The record is authoritative for exactly the case the ref cannot see. `active` from ref
/// shape means *this ref has commits the baseline lacks*, which is true of a phase whose run
/// died halfway through and of one opened this morning. Where a record exists it separates
/// them, and `source` says which reading the row is.
///
/// Where none exists the answer stays ref-derived, and that arm is not a fallback to be
/// removed later. RFC-0028 §3: *"refs without run records exist forever"* — every phase in
/// every existing repository, and every phase a person opens with `git switch -c`, which is
/// `PHASES.md`'s own documented flow.
fn state_of(
    root: &Path,
    phase: &crate::git::PhaseRef,
    base: &crate::git::Baseline,
    record: Option<&Record>,
) -> (String, &'static str) {
    let inferred = crate::git::ref_state(root, phase, base);
    match record {
        Some(rec) if inferred == "active" => (rec.state().to_string(), "record"),
        _ => (inferred.to_string(), "ref"),
    }
}

/// What a ref's tip commit says: its hash, its author, and its author date.
struct Tip {
    sha: String,
    owner: String,
    date: String,
}

/// Every local and remote-tracking ref's tip, in one `for-each-ref`, keyed by the short name
/// [`crate::git::phase_refs`] gives `git_ref`.
///
/// `%(authorname)` and `%(authordate:short)` are what `log -1 --format=%an` and `%as` printed
/// per ref before #2261: the author, not the committer, and no mailmap in either.
fn tips(root: &Path) -> Result<HashMap<String, Tip>> {
    let listed = crate::git::Git::new(root)
        .args([
            "for-each-ref",
            "--format=%(refname:short)%00%(objectname)%00%(authorname)%00%(authordate:short)",
            "refs/heads",
            "refs/remotes",
        ])
        .run()
        .map_err(|why| said("for-each-ref", &why))?;
    Ok(listed
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\0');
            let name = f.next()?.to_string();
            let tip = Tip {
                sha: f.next()?.to_string(),
                owner: f.next()?.to_string(),
                date: f.next()?.to_string(),
            };
            Some((name, tip))
        })
        .collect())
}

/// The commits on any phase ref that the baseline lacks, read in one `git log`.
///
/// Per ref this was a `rev-list --count <ref> ^<base>` and a `log --reverse --format=%as` of the
/// same range — two processes a ref, on every `cycle` (#2261). One walk over every tip at once
/// holds the union, and each ref's share of it is what its tip reaches inside it: a commit the
/// ref reaches and the baseline does not is reached only through commits the baseline also does
/// not reach, so the walk never has to leave the set.
struct Unique {
    /// Hash → (position in the walk's output, parents, author date).
    commits: HashMap<String, (usize, Vec<String>, String)>,
}

impl Unique {
    fn read(root: &Path, tips: &[&str], base: Option<&str>) -> Result<Self> {
        let mut commits = HashMap::new();
        if tips.is_empty() {
            return Ok(Self { commits });
        }
        let not_base = base.map(|b| format!("^{b}"));
        let lines = crate::git::Git::new(root)
            .args(["log", "--format=%H%x00%P%x00%as"])
            .revs(tips.iter().copied().chain(not_base.as_deref()))
            .run()
            .map_err(|why| said("log", &why))?;
        for (i, line) in lines.lines().enumerate() {
            let mut f = line.split('\0');
            let (Some(sha), Some(parents), Some(date)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            let parents = parents.split_whitespace().map(str::to_string).collect();
            commits.insert(sha.to_string(), (i, parents, date.to_string()));
        }
        Ok(Self { commits })
    }

    /// How many commits `tip` holds that the baseline does not, and the date of the first.
    ///
    /// "First" is the one `git log --reverse <ref> ^<base>` printed first: the last in the
    /// walk's own order. **One edge differs from that per-ref read.** git orders a walk by
    /// committer date, so where commit dates are skewed, the union of every ref can interleave
    /// one ref's commits differently from a walk of that ref alone, and `started` can name
    /// another of that ref's own commits. Without skew the two orders agree.
    fn of(&self, tip: &str) -> (usize, Option<&str>) {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut stack = vec![tip];
        let mut first: Option<(usize, &str)> = None;
        while let Some(sha) = stack.pop() {
            let Some((pos, parents, date)) = self.commits.get(sha) else {
                continue;
            };
            if !seen.insert(sha) {
                continue;
            }
            if first.is_none_or(|(p, _)| *pos > p) {
                first = Some((*pos, date.as_str()));
            }
            stack.extend(parents.iter().map(String::as_str));
        }
        (seen.len(), first.map(|(_, d)| d))
    }
}

/// Every ref's phase record, read in one `cat-file --batch` rather than a `git show` each.
///
/// A record that does not parse costs its row the record, not the table its run: the lossy
/// arm of [`record::read`], for `cmd/run/receipt.rs`'s reason applied to a different file.
///
/// Nor does one git could not return (#3138). Most refs have no record, so telling that one from
/// none is one more process on every `cycle`, which a hook runs at the end of each turn. The row
/// then says `source: ref`, which is what it is.
pub(crate) fn records(root: &Path, phases: &[crate::git::PhaseRef]) -> HashMap<String, Record> {
    records_and_refusals(root, phases).0
}

/// [`records`], and why each record that is there was not read (#3280).
///
/// Only `yidam phases` says so. `cycle`, `due` and `status` read the same table for a count.
fn records_and_refusals(
    root: &Path,
    phases: &[crate::git::PhaseRef],
) -> (HashMap<String, Record>, Vec<String>) {
    let specs: Vec<String> = phases
        .iter()
        .map(|p| format!("{}:{}", p.git_ref, record::path(record::slug_of(&p.name))))
        .collect();
    let mut blobs = crate::cmd::lint::history::read_blobs(root, &specs);
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    let mut read = HashMap::new();
    let mut refused = Vec::new();
    for (p, spec) in phases.iter().zip(&specs) {
        let Some(text) = blobs.remove(spec) else {
            continue;
        };
        match Record::parse(spec, &text).needed(spec) {
            Ok(rec) => {
                read.insert(p.git_ref.clone(), rec);
            }
            Err(why) => refused.push(format!("{:#}", crate::newer::explain(why, &pin))),
        }
    }
    (read, refused)
}

/// What each ref settles onto, by the baseline its record names (#2840).
///
/// A ref with no record, or with one that names no baseline, is compared with `main` or `master`:
/// all that every ref was compared with before the record held it.
pub(crate) fn baselines(
    root: &Path,
    phases: &[crate::git::PhaseRef],
    records: &HashMap<String, Record>,
) -> Result<crate::git::Baselines> {
    // Only a phase: `rigpa/q2` can carry the record of `phase/q2`, and settles onto `main`.
    let recorded = phases
        .iter()
        .filter(|p| p.kind == crate::git::RefKind::Phase)
        .filter_map(|p| {
            let baseline = records.get(&p.git_ref)?.input.baseline.clone()?;
            Some((p.git_ref.clone(), baseline))
        })
        .collect();
    crate::git::Baselines::read(root, phases, &recorded)
}

/// How many refs are in each state, by the baselines [`collect_phases`] compares them with.
pub(crate) fn phase_tally(root: &Path) -> Result<crate::git::PhaseTally> {
    let refs = phase_refs(root)?;
    if refs.is_empty() {
        return Ok(Default::default());
    }
    let base = baselines(root, &refs, &records(root, &refs))?;
    Ok(crate::git::phase_tally(root, &refs, &base))
}

/// "substrate-survey" → "Substrate survey"
fn humanize(slug: &str) -> String {
    let spaced = slug.replace(['-', '_'], " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => spaced,
    }
}

/// Every inquiry ref, read in a fixed number of git processes however many refs there are.
///
/// It was four to six a ref (#2261): author, start date, unique-commit count, ancestry and
/// the phase record were each asked of each ref, and a corpus of two hundred refs spent most of
/// a `cycle` here. Now one `for-each-ref` gives every tip, one `log` every unique commit, one
/// `for-each-ref --merged` the ancestry, and one `cat-file` every record. The rewritten check's
/// `git cherry` is one pass for every ref that has not settled by ancestry, once there are
/// enough of them to pay for it (#2292); a ref whose commits are not all upstream still pays
/// [`crate::git::ref_state`]'s squash check on its own.
pub(crate) fn collect_phases(root: &Path) -> Result<Vec<PhaseRow>> {
    collect_with_refusals(root).map(|(rows, _)| rows)
}

/// [`collect_phases`], and why each phase record that is there was not read.
fn collect_with_refusals(root: &Path) -> Result<(Vec<PhaseRow>, Vec<String>)> {
    // Local *and* remote-tracking, via `crate::git::phase_refs`. This listed
    // `refs/heads/{ma,rigpa}` only, which is invisible in a fresh clone — see that
    // function for what it cost.
    let phases = phase_refs(root)?;
    if phases.is_empty() {
        return Ok(Default::default());
    }

    let (mut records, refused) = records_and_refusals(root, &phases);
    let baselines = baselines(root, &phases, &records)?;
    let tips = tips(root)?;
    // Commits and start date are relative to the ref's baseline: only work unique to the phase
    // counts. With no baseline every commit a ref reaches is its own, as `rev-list --count
    // <ref>` counted it. One walk for each baseline.
    let mut shas: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    for p in &phases {
        if let Some(tip) = tips.get(&p.git_ref) {
            let base = baselines.of(&p.git_ref).name.as_deref();
            shas.entry(base).or_default().push(&tip.sha);
        }
    }
    let unique: HashMap<Option<&str>, Unique> = shas
        .iter()
        .map(|(base, shas)| Ok((*base, Unique::read(root, shas, *base)?)))
        .collect::<Result<_>>()?;

    let positions = phases
        .iter()
        .any(|p| p.kind == crate::git::RefKind::Position);

    let mut rows = Vec::new();
    for phase in &phases {
        // The ref to read is not the phase's name when the phase lives only on a remote.
        let ref_name = phase.git_ref.as_str();
        let slug = record::slug_of(&phase.name);
        let tip = tips.get(ref_name);

        let owner = tip.map_or_else(|| "unknown".to_string(), |t| t.owner.clone());
        let baseline = baselines.of(ref_name);
        let (commits, first) = tip
            .zip(unique.get(&baseline.name.as_deref()))
            .map_or((0, None), |(t, unique)| unique.of(&t.sha));
        // A phase with no unique commits yet falls back to the tip commit's date, and so does
        // every phase where there is no baseline to be unique against.
        let first = first.filter(|_| baseline.name.is_some());
        let started = first
            .filter(|d| !d.is_empty())
            .or(tip.map(|t| t.date.as_str()))
            .unwrap_or("—")
            .to_string();

        // Only a phase settles onto a recorded baseline: see [`baselines`].
        let record = records.remove(ref_name);
        let settling = record
            .as_ref()
            .filter(|_| phase.kind == crate::git::RefKind::Phase);
        let named = settling.and_then(|rec| rec.input.baseline.as_deref());
        let assumed = settling
            .zip(baseline.name.as_deref())
            // Compared with a position, or with the default its record names, it was read.
            .map(|(_, base)| !baselines.is_recorded(ref_name) && named != Some(base));
        let settle_asks = named.map_or(positions, crate::cmd::phase::is_position);
        let (state, source) = state_of(root, phase, baseline, record.as_ref());
        rows.push(PhaseRow {
            name: humanize(slug),
            state,
            r#type: record.map(|rec| rec.r#type),
            source,
            baseline_assumed: assumed,
            baseline: baseline.name.clone(),
            settle_asks,
            ref_name: ref_name.to_string(),
            owner,
            started,
            commits,
        });
    }

    Ok((rows, refused))
}

pub(crate) fn render_phases(rows: &[PhaseRow]) -> String {
    if rows.is_empty() {
        return "No inquiry refs (no ma/*, rigpa/* or phase/* branches).".to_string();
    }

    const N: usize = 7;
    let headers = [
        "Phase", "Type", "State", "Ref", "Owner", "Started", "Commits",
    ];
    let cells: Vec<[String; N]> = rows
        .iter()
        .map(|r| {
            [
                r.name.clone(),
                // Em dash rather than an empty cell: a blank reads as a value that failed to
                // render, and this is the ordinary state of every phase that predates the
                // record.
                r.r#type.clone().unwrap_or_else(|| "\u{2014}".to_string()),
                r.state.clone(),
                r.ref_name.clone(),
                r.owner.clone(),
                r.started.clone(),
                r.commits.to_string(),
            ]
        })
        .collect();

    let widths: Vec<usize> = (0..N)
        .map(|i| {
            cells
                .iter()
                .map(|c| c[i].chars().count())
                .chain(std::iter::once(headers[i].chars().count()))
                .max()
                .unwrap_or(0)
        })
        .collect();

    let mut lines = Vec::with_capacity(rows.len() + 2);
    let fmt_row = |cols: [&str; N]| -> String {
        cols.iter()
            .enumerate()
            .map(|(i, c)| format!("{c:<width$}", width = widths[i]))
            .collect::<Vec<_>>()
            .join("   ")
            .trim_end()
            .to_string()
    };

    lines.push(fmt_row(headers));
    lines.push(
        widths
            .iter()
            .map(|w| "\u{2500}".repeat(*w))
            .collect::<Vec<_>>()
            .join("   "),
    );
    for c in &cells {
        lines.push(fmt_row([&c[0], &c[1], &c[2], &c[3], &c[4], &c[5], &c[6]]));
    }

    // Said once, at the foot, rather than in a column. Every phase in every repository today
    // is ref-inferred (RFC-0028 §3), so a per-row marker would mark every row and tell a
    // reader nothing; what is worth saying is how many rows are an inference and what writes
    // the evidence instead.
    let inferred = rows
        .iter()
        .filter(|r| r.source == "ref" && r.is_in_flight())
        .count();
    if inferred > 0 {
        lines.push(String::new());
        lines.push(format!(
            "{inferred} in-flight row(s) carry no phase record that was read, so their state is \
             inferred from the ref.\n`yidam phase start` snapshots what a phase begins from; \
             `yidam phase run` records its steps."
        ));
    }
    // By name, unlike the count above: which phase settles elsewhere is what a reader has to know.
    let assumed: Vec<&PhaseRow> = rows
        .iter()
        .filter(|r| r.baseline_assumed == Some(true) && r.is_in_flight())
        .collect();
    if let Some(base) = assumed.first().and_then(|r| r.baseline.as_deref()) {
        let refs: Vec<&str> = assumed.iter().map(|r| r.ref_name.as_str()).collect();
        lines.push(String::new());
        lines.push(format!(
            "{} in-flight row(s) are compared with {base} because it was assumed: their phase \
             record names no baseline, or one that is not here.\n  {}",
            refs.len(),
            refs.join("\n  ")
        ));
        if assumed.iter().any(|r| r.settle_asks) {
            lines.push(
                "`yidam phase settle` asks which baseline to use. Name it with \
                 `--baseline <branch>`."
                    .to_string(),
            );
        }
    }
    lines.join("\n")
}

/// Print the table of inquiry refs (`ma/*`, `rigpa/*` and `phase/*` branches), each with the
/// state that distinguishes work in flight from work already settled.
#[derive(serde::Serialize)]
struct PhasesReport<'a> {
    phases: &'a [PhaseRow],
}

pub fn phases(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let (rows, refused) =
        collect_with_refusals(&root).context("git could not be asked for the inquiry branches")?;
    for why in &refused {
        crate::stderr::log_line!("warning: a phase record was not read: {why}");
    }
    crate::report::finish(&root, format, PhasesReport { phases: &rows }, |p| {
        println!("{}", render_phases(p.phases))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    use crate::git::fixture::git;

    fn init_repo() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        crate::git::fixture::write(&root, "a.txt", "a");
        crate::git::fixture::repo(&root, "chore: genesis — test");
        (tmp, root)
    }

    /// A phase that exists only as a remote-tracking ref is found and read.
    ///
    /// This is the fresh-clone shape — the one CI has — and it used to score zero.
    /// Built by fetching from a second repository rather than by writing the ref by
    /// hand, so the ref is real and `git log` against it resolves.
    #[test]
    fn collect_phases_finds_a_remote_only_phase() {
        let (_origin_tmp, origin) = init_repo();
        git(&origin, &["checkout", "-q", "-b", "ma/auditor"]);
        std::fs::write(origin.join("b.txt"), "b").unwrap();
        git(&origin, &["add", "."]);
        git(
            &origin,
            &["commit", "-q", "-m", "establish: the auditor's first node"],
        );
        git(&origin, &["checkout", "-q", "main"]);

        let (_tmp, root) = init_repo();
        git(
            &root,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git(&root, &["fetch", "-q", "origin"]);

        // No local ma/* branch exists here at all.
        let rows = collect_phases(&root).unwrap();
        assert_eq!(
            rows.len(),
            1,
            "{:?}",
            rows.iter().map(|r| &r.ref_name).collect::<Vec<_>>()
        );
        assert_eq!(rows[0].name, "Auditor");
        assert_eq!(rows[0].ref_name, "origin/ma/auditor");
        assert_eq!(rows[0].owner, crate::git::fixture::FIXTURE_AUTHOR);
        // A remote-only *position*, so it lands in `positions` — the assertion here was
        // `active == 1`, which is the conflation this split exists to undo.
        assert_eq!(rows[0].state, "position");
        assert_eq!(phase_tally(&root).unwrap().positions, 1);
    }

    /// The same phase locally and on the remote is one row, read from the local ref.
    ///
    /// The branch carries a commit of its own so that it is genuinely ahead of the baseline.
    /// Branched at `main` and left there it has nothing in flight, and `phase_tally` reads
    /// that — correctly — as settled, which would make this test about the wrong thing.
    #[test]
    fn a_phase_on_both_sides_is_one_row() {
        let (_origin_tmp, origin) = init_repo();
        git(&origin, &["checkout", "-q", "-b", "rigpa/schema-reach"]);
        std::fs::write(origin.join("c.txt"), "c").unwrap();
        git(&origin, &["add", "."]);
        git(
            &origin,
            &["commit", "-q", "-m", "revise: the schema reaches"],
        );
        git(&origin, &["checkout", "-q", "main"]);

        let (_tmp, root) = init_repo();
        git(
            &root,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git(&root, &["fetch", "-q", "origin"]);
        git(
            &root,
            &["branch", "rigpa/schema-reach", "origin/rigpa/schema-reach"],
        );

        let rows = collect_phases(&root).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].ref_name, "rigpa/schema-reach");
        assert_eq!(phase_tally(&root).unwrap().active, 1);
    }

    #[test]
    fn collect_phases_reports_unique_commits() {
        let (_tmp, root) = init_repo();
        git(&root, &["checkout", "-q", "-b", "ma/substrate-survey"]);
        std::fs::write(root.join("b.txt"), "b").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-q", "-m", "establish: substrate map"]);
        git(&root, &["checkout", "-q", "main"]);

        let rows = collect_phases(&root).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].ref_name, "ma/substrate-survey");
        assert_eq!(rows[0].name, "Substrate survey");
        assert_eq!(rows[0].owner, crate::git::fixture::FIXTURE_AUTHOR);
        assert_eq!(rows[0].commits, 1);
        assert!(!rows[0].started.is_empty());
    }

    /// Two refs that share unique history each count what *their* tip reaches.
    ///
    /// The commits are read in one walk over every tip (#2261), so a ref's share is computed
    /// from the union rather than read off its own walk. `phase/b` branches off `phase/a`: it
    /// holds all three commits and starts where `phase/a` starts, and `phase/a` holds two.
    #[test]
    fn refs_sharing_unique_history_count_their_own_share() {
        let (_tmp, root) = init_repo();
        git(&root, &["checkout", "-q", "-b", "phase/a"]);
        crate::git::fixture::write(&root, "a1", "1");
        crate::git::fixture::commit_at(&root, "establish: a first", "2026-03-01T12:00:00Z");
        crate::git::fixture::write(&root, "a2", "2");
        crate::git::fixture::commit_at(&root, "establish: a second", "2026-03-05T12:00:00Z");
        git(&root, &["checkout", "-q", "-b", "phase/b"]);
        crate::git::fixture::write(&root, "b1", "3");
        crate::git::fixture::commit_at(&root, "establish: b first", "2026-03-09T12:00:00Z");
        git(&root, &["checkout", "-q", "main"]);

        let rows = collect_phases(&root).unwrap();
        let row = |r: &str| rows.iter().find(|x| x.ref_name == r).unwrap();
        assert_eq!(row("phase/a").commits, 2);
        assert_eq!(row("phase/b").commits, 3);
        assert_eq!(row("phase/a").started, "2026-03-01");
        assert_eq!(row("phase/b").started, "2026-03-01");
    }

    #[test]
    fn collect_phases_includes_rigpa_refs() {
        let (_tmp, root) = init_repo();
        git(&root, &["branch", "rigpa/glacial-review"]);

        let rows = collect_phases(&root).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].ref_name, "rigpa/glacial-review");
        assert_eq!(rows[0].commits, 0);
    }

    #[test]
    fn render_phases_aligns_columns() {
        let rows = vec![
            PhaseRow {
                name: "Substrate survey".into(),
                state: "position".into(),
                r#type: None,
                source: "ref",
                baseline_assumed: None,
                baseline: None,
                settle_asks: false,
                ref_name: "ma/substrate".into(),
                owner: "goedelsoup".into(),
                started: "2026-06-20".into(),
                commits: 12,
            },
            PhaseRow {
                name: "Glacial review".into(),
                state: "settled".into(),
                r#type: Some("Synthesis".into()),
                source: "ref",
                baseline_assumed: None,
                baseline: None,
                settle_asks: false,
                ref_name: "rigpa/glacial".into(),
                owner: "goedelsoup".into(),
                started: "2026-06-28".into(),
                commits: 4,
            },
        ];
        let out = render_phases(&rows);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].starts_with("Phase"));
        assert!(lines[1].starts_with('\u{2500}'));
        assert!(lines[2].contains("ma/substrate"));
        assert!(lines[3].contains("rigpa/glacial"));
        // The state is the column that distinguishes the two, and it is rendered.
        assert!(lines[2].contains("position"), "{}", lines[2]);
        assert!(lines[3].contains("settled"), "{}", lines[3]);
    }

    #[test]
    fn render_phases_empty_state() {
        assert!(render_phases(&[]).contains("No inquiry refs"));
    }

    /// A phase merged into the baseline is settled, not active. This is the defect: a
    /// derived repository reported 26 active phases while holding exactly one, because
    /// nothing asked whether the work had already landed.
    #[test]
    fn a_merged_phase_is_settled_not_active() {
        let (_tmp, root) = init_repo();
        git(&root, &["checkout", "-q", "-b", "phase/outcome-axis"]);
        std::fs::write(root.join("b.txt"), "b").unwrap();
        git(&root, &["add", "."]);
        git(
            &root,
            &["commit", "-q", "-m", "establish: the outcome axis"],
        );
        git(&root, &["checkout", "-q", "main"]);
        git(
            &root,
            &[
                "merge",
                "--no-ff",
                "-q",
                "-m",
                "phase: outcome axis — one node",
                "phase/outcome-axis",
            ],
        );

        let tally = phase_tally(&root).unwrap();
        assert_eq!(tally.settled, 1, "{tally:?}");
        assert_eq!(tally.active, 0, "{tally:?}");
    }

    /// The one genuinely in-flight phase is the one that has not landed.
    #[test]
    fn an_unmerged_phase_is_active() {
        let (_tmp, root) = init_repo();
        git(&root, &["checkout", "-q", "-b", "phase/batchelder-lineage"]);
        std::fs::write(root.join("b.txt"), "b").unwrap();
        git(&root, &["add", "."]);
        git(
            &root,
            &["commit", "-q", "-m", "open: where the line starts"],
        );
        git(&root, &["checkout", "-q", "main"]);

        let tally = phase_tally(&root).unwrap();
        assert_eq!(tally.active, 1, "{tally:?}");
        assert_eq!(tally.settled, 0, "{tally:?}");
    }

    /// An elector position is neither. It sits ahead of the baseline permanently and is
    /// not work awaiting settlement — counting it as an active phase is the category error
    /// that made three standing positions read as three phases in flight.
    #[test]
    fn a_position_is_never_active_nor_settled() {
        let (_tmp, root) = init_repo();
        git(&root, &["checkout", "-q", "-b", "ma/auditor"]);
        std::fs::write(root.join("b.txt"), "b").unwrap();
        git(&root, &["add", "."]);
        git(
            &root,
            &["commit", "-q", "-m", "establish: the auditor reads"],
        );
        git(&root, &["checkout", "-q", "main"]);

        let tally = phase_tally(&root).unwrap();
        assert_eq!(tally.positions, 1, "{tally:?}");
        assert_eq!(tally.active, 0, "{tally:?}");
        assert_eq!(tally.settled, 0, "{tally:?}");

        // And still a position once its work is on the baseline — merging an elector's
        // position does not convert it into settled bounded work.
        git(
            &root,
            &[
                "merge",
                "--no-ff",
                "-q",
                "-m",
                "transport: the auditor",
                "ma/auditor",
            ],
        );
        let tally = phase_tally(&root).unwrap();
        assert_eq!(tally.positions, 1, "{tally:?}");
        assert_eq!(tally.settled, 0, "{tally:?}");
    }
}

/// `yidam phases`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct PhasesArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl PhasesArgs {
    /// Run `yidam phases` as these arguments ask.
    pub fn run(self) -> Result<()> {
        phases(self.root.as_deref(), self.format.value)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::PhasesArgs;

    #[derive(Parser)]
    struct PhasesArgsHarness {
        #[command(flatten)]
        args: PhasesArgs,
    }

    fn phases_args(argv: &[&str]) -> Result<PhasesArgs, clap::Error> {
        PhasesArgsHarness::try_parse_from(std::iter::once("phases").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn phases_declares_root_and_the_shared_format() {
        assert_eq!(
            crate::cmd::args::declared::<PhasesArgsHarness>(),
            [
                crate::cmd::args::ROOT_DECLARED,
                crate::cmd::args::FORMAT_DECLARED
            ]
        );
    }

    #[test]
    fn phases_bare_reads_here_as_text() {
        let a = phases_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn phases_flags_land_in_their_own_fields() {
        let a = phases_args(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn phases_refuses_a_format_it_does_not_have() {
        let e = phases_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
