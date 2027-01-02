//! The phase record — what a phase began from, and what it has done since.
//!
//! `prelude/PHASES.md` specifies a phase as a name, an **input state**, a body of agent work,
//! declared outputs and a `--no-ff` merge. Until this record nothing in a repository held any
//! of it: `cmd/phases.rs` derived a phase's state from its ref's namespace, so *active* meant
//! *a ref matching a glob* and an interrupted phase was indistinguishable from a healthy one.
//!
//! # Why it is committed, and on the phase's own branch
//!
//! RFC-0028 §3 ranks two evidence sources: *"where a run record exists **for a ref**, the
//! record is authoritative for state."* For a ref — not for the checkout. `yidam phases` reads
//! remote-tracking refs, which is the fresh-clone shape CI has, and a record that lived only
//! in a working tree would answer for the one branch somebody happens to be standing on and
//! for no other. So the record is a committed file on `phase/<slug>`, read back with
//! `git show <ref>:<path>`, and a phase opened on a machine you have never seen is as legible
//! as one you opened yourself.
//!
//! # What the snapshot pins, and why the kuten revision is in it twice
//!
//! [`Input`] is RFC-0026 §1's input state — *"a commit sha plus a digest over the config and
//! manifest that governed it"* — plus the kuten the phase's declared type was validated
//! against. The commit sha already pins the vendored kuten in-tree, so the revision is
//! redundant *as data*; it is recorded anyway for RFC-0026's own reason, that
//! `has this already run against this corpus` should be **an equality check rather than a
//! heuristic**. Comparing two integers answers *was this phase started against the kuten this
//! repository now holds*; reaching the same answer from the sha means re-reading a file out of
//! a commit and re-parsing it, which is the heuristic in a costume.
//!
//! RFC-0028 §2's refuse-or-annotate rule then applies to the pair: *"a run record must not
//! validate its type against a list that changed under it."* [`Record::revision_skew`] is that
//! comparison, and every surface that reads a record reports it rather than proceeding
//! quietly.
//!
//! # No clock
//!
//! For `cmd/run/receipt.rs`'s reason, unchanged: the commit carrying the record has a
//! committer date, which is the real one, and a second date written into the file would be the
//! same fact recorded twice with only one forgeable copy.

use std::path::Path;

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use yidam_core::yaml::Value;

use crate::newer::{explain, PinAt};
use crate::record_format::{self, Answer, UnknownKeys};

/// The record format's version, here from the first commit for the reason
/// [`crate::cmd::run::receipt::FORMAT_VERSION`] gives: a field added after release strands
/// every already-shipped producer, and the failure lands at the reader.
pub const FORMAT_VERSION: u32 = 1;

/// Where a phase's record lives.
///
/// One file per phase, under `.yidam/phases/`, beside `.yidam/runs/` for the same reason that
/// directory gives: the series is this file's git history, which is where a repository's
/// series of anything already lives.
pub fn path(slug: &str) -> String {
    format!(".yidam/phases/{slug}.yml")
}

/// `phase/outcome-axis` → `outcome-axis`; `outcome-axis` → itself.
///
/// Takes the last segment rather than stripping a known prefix, so a remote-tracking
/// `origin/phase/outcome-axis` and a local `phase/outcome-axis` resolve to one record.
pub fn slug_of(ref_or_name: &str) -> &str {
    ref_or_name.rsplit('/').next().unwrap_or(ref_or_name)
}

/// The state a phase's inputs were snapshotted at when it opened.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Input {
    /// The baseline commit the phase branched from. Never the working tree.
    pub commit: String,
    /// The branch the phase settles back onto: `main`, `master` or an elector's `ma/<name>`
    /// (#2840). The commit cannot say, because two baselines can stand at one.
    ///
    /// Absent from a record an older binary wrote, and where the phase began on a branch that is
    /// no baseline. A binary older than this key reads past it, and its `phase run` writes the
    /// record back without it: [`refuse_unknown_keys`] is later than 0.39.0. That leaves a record
    /// that names none rather than one that names the wrong one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<String>,
    /// `.yidam/capabilities.toml`'s digest at `commit`, or the digest of nothing where that
    /// commit holds none.
    pub manifest_sha256: String,
    /// `.yidam/config.toml`'s digest at `commit`, in the same form.
    pub config_sha256: String,
    /// The kuten the repository declared at `commit`, if it declared one there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kuten: Option<String>,
    /// That kuten's revision — the field [`Record::revision_skew`] compares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kuten_revision: Option<u32>,
}

/// What the executor did about one step of the phase's plan.
///
/// The vocabulary is [`crate::cmd::run::Outcome`]'s, carried rather than restated: a step this
/// says `ran` is one the run reported as having been invoked, and a consumer comparing a
/// receipt against this record is comparing two records of one event.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Step {
    pub step: String,
    /// `ran` or `skipped`, as the run reported it.
    pub outcome: String,
    /// The commit the step landed, where it landed one. A step that recomputed the bytes
    /// already committed lands nothing, and that is not a failure — see
    /// `cmd/run`'s `unchanged_outputs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

/// One phase, as the repository holds it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Record {
    pub format_version: u32,
    /// The phase's slug — the ref's last segment, and this file's stem.
    pub phase: String,
    /// The type declared at `start`, validated against the vendored kuten's list where the
    /// repository holds one. Free text where it holds none, because a repository with no
    /// kuten has no list to be wrong about — RFC-0028 Erratum 1: *"`render_block`'s no-kuten
    /// arm prints no types at all, and that is correct."*
    pub r#type: String,
    pub input: Input,
    /// The plan `yidam phase run` resolved, in the order it resolved it. Absent until a run
    /// begins, which is the difference between *a phase that has not run* and *a phase whose
    /// run stopped partway* — the two [`Record::state`] has to tell apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<String>>,
    /// Steps recorded as they completed. The prefix of `plan` this phase has got through.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub completed: Vec<Step>,
}

impl Record {
    /// A phase at its opening: a snapshot, a declared type, and no run.
    pub fn opened(slug: &str, r#type: &str, input: Input) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            phase: slug.to_string(),
            r#type: r#type.to_string(),
            input,
            plan: None,
            completed: Vec::new(),
        }
    }

    pub fn to_yaml(&self) -> Result<String> {
        yidam_core::yaml::to_string(self).context("serializing the phase record")
    }

    /// `text` as the record at `file`, or what it is instead.
    pub(crate) fn parse(file: &str, text: &str) -> Answer<Self> {
        record_format::yaml(file, text, FORMAT_VERSION)
    }

    /// Whether `step` is already recorded as done, which is what makes a run resumable.
    pub fn is_completed(&self, step: &str) -> bool {
        self.completed.iter().any(|s| s.step == step)
    }

    /// The steps of the resolved plan this phase has not got through yet.
    pub fn remaining(&self) -> Vec<String> {
        self.plan
            .iter()
            .flatten()
            .filter(|s| !self.is_completed(s))
            .cloned()
            .collect()
    }

    /// What this record says the phase is: `active` or `interrupted`.
    ///
    /// **It never says `settled`,** and the omission is the design rather than a gap. A record
    /// is committed on the phase's own branch, so it is written strictly before the merge that
    /// settles the phase and could only claim settlement by predicting one. Settlement is a
    /// fact about the *baseline* — is this ref an ancestor of it — which is the question
    /// [`crate::git::ref_state`] already answers and the reason RFC-0028 §3 keeps both sources
    /// and ranks them instead of collapsing them into one.
    ///
    /// So the record answers the one thing the ref cannot: a plan was resolved and its steps
    /// did not all complete, which from outside the process is indistinguishable from a
    /// healthy phase nobody has touched today.
    pub fn state(&self) -> &'static str {
        match self.plan.as_deref() {
            Some(plan) if plan.iter().any(|s| !self.is_completed(s)) => "interrupted",
            _ => "active",
        }
    }

    /// Whether the kuten has moved under this phase since it opened.
    ///
    /// `Some((then, now))` when the repository's declared revision differs from the one the
    /// phase's type was validated against. RFC-0028 §2 is the rule — *cross-revision
    /// comparison refuses or annotates, never silently proceeds* — and every reader here
    /// annotates: a phase in flight across a re-vendor is an ordinary event and refusing to
    /// report on it would strand the work rather than the mismatch.
    pub fn revision_skew(&self, held: Option<u32>) -> Option<(Option<u32>, Option<u32>)> {
        (self.input.kuten_revision != held).then_some((self.input.kuten_revision, held))
    }
}

/// The record committed at `git_ref`: `None` where the ref carries none, `Err` where it
/// carries one that does not parse, or one in a later format.
///
/// Reads through `git show` rather than the working tree, which is what lets one repository
/// answer for a phase that exists only as `origin/phase/<slug>`.
///
/// **Absence and malformation are different answers**, and the two callers want different
/// things from them. A command acting on *this* phase must not read a corrupted record as an
/// unrecorded one and tell somebody to open the phase they are standing in; a table of
/// twenty-six refs must not be wedged by one bad file. So the distinction is made here, and the
/// table — `crate::cmd::phases::collect_phases`, which reads every record in one `cat-file` —
/// discards it.
pub fn read(root: &Path, git_ref: &str, slug: &str) -> Result<Option<Record>> {
    let file = named(git_ref, slug);
    let Some(text) = text(root, &file)? else {
        return Ok(None);
    };
    Record::parse(&file, &text)
        .needed(&file)
        .map(Some)
        .map_err(|why| explain(why, &PinAt::Disk(root.to_path_buf())))
}

/// The record at `git_ref`, as git and an error name it.
fn named(git_ref: &str, slug: &str) -> String {
    format!("{git_ref}:{}", path(slug))
}

/// The text of the record `file` names, or `None` where the ref carries none.
fn text(root: &Path, file: &str) -> Result<Option<String>> {
    let out = crate::git::Git::new(root)
        .arg("show")
        .rev(file)
        .output()
        .context("reading the phase record out of git")?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8(out.stdout).with_context(|| format!("{file} is not UTF-8"))?;
    Ok(Some(text))
}

/// What `commit` holds where a phase named `slug` keeps its record (#3361): `None` for nothing,
/// `Some(Ok)` for a record this binary reads and knows every key of, and `Some(Err)` for anything
/// else, with what it is.
///
/// Absence is asked of the tree and not read off a failure. `git show` fails for a blob this clone
/// lacks too, and it prints a link's target and a directory's listing as if each were a record.
pub(crate) fn held(root: &Path, commit: &str, slug: &str) -> Result<Option<Result<()>>> {
    let entry = crate::git::Git::new(root)
        .args(["ls-tree", commit])
        .paths([path(slug)])
        .run()?;
    // `<mode> <type> <object>\t<path>`, or nothing.
    let mut fields = entry.split_whitespace();
    let (Some(mode), Some(kind)) = (fields.next(), fields.next()) else {
        return Ok(None);
    };
    let file = named(commit, slug);
    let other = match (mode, kind) {
        ("120000", _) => "a symbolic link",
        (_, "blob") => return Ok(Some(whole(root, commit, slug))),
        (_, "tree") => "a directory",
        _ => "a submodule",
    };
    Ok(Some(Err(anyhow::anyhow!("{file} is {other}, not a file"))))
}

/// Whether the record a commit is known to hold can be read, and holds no key unknown here.
fn whole(root: &Path, commit: &str, slug: &str) -> Result<()> {
    if read(root, commit, slug)?.is_none() {
        anyhow::bail!("git could not read {}", named(commit, slug));
    }
    refuse_unknown_keys(root, commit, slug)
}

/// Refuse to rewrite the record at `git_ref` where it holds a key this binary does not know
/// (#3431): the write would drop it. A new field does not move `format_version`, so [`read`] reads
/// such a record.
///
/// Asked before the first commit of a run. A record refused between two steps would leave the
/// first step's commits on the branch, and nothing that says it ran.
pub(crate) fn refuse_unknown_keys(root: &Path, git_ref: &str, slug: &str) -> Result<()> {
    let file = named(git_ref, slug);
    let Some(text) = text(root, &file)? else {
        return Ok(());
    };
    unknown_keys(&file, &text)?
        .refuse()
        .map_err(|why| explain(why.into(), &PinAt::Disk(root.to_path_buf())))
}

/// Each key of `text` that no type here takes: in the record, in `input` and in each step.
fn unknown_keys(file: &str, text: &str) -> Result<UnknownKeys> {
    fn note<T: DeserializeOwned>(unknown: &mut UnknownKeys, under: &str, at: Option<&Value>) {
        let keys = at.and_then(Value::as_mapping).into_iter();
        let names = keys.flat_map(|m| m.keys()).filter_map(Value::as_str);
        unknown.note::<T>(under, names);
    }
    let held: Value =
        yidam_core::yaml::from_str(text).with_context(|| format!("{file} does not parse"))?;
    let mut unknown = UnknownKeys::new(file);
    note::<Record>(&mut unknown, "", Some(&held));
    note::<Input>(&mut unknown, "input.", held.get("input"));
    let steps = held.get("completed").and_then(Value::as_sequence);
    for step in steps.into_iter().flatten() {
        note::<Step>(&mut unknown, "completed.", Some(step));
    }
    Ok(unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> Input {
        Input {
            commit: "a".repeat(40),
            baseline: Some("main".into()),
            manifest_sha256: "m".repeat(64),
            config_sha256: "c".repeat(64),
            kuten: Some("inquiry".into()),
            kuten_revision: Some(2),
        }
    }

    fn parsed(text: &str) -> Result<Record> {
        Record::parse("a record", text).needed("a record")
    }

    fn opened() -> Record {
        Record::opened("outcome-axis", "Investigation", input())
    }

    #[test]
    fn a_record_carries_its_format_version_first() {
        let y = opened().to_yaml().unwrap();
        assert!(y.starts_with("format_version: 1\n"), "{y}");
    }

    /// The property the absent clock buys — `cmd/run/receipt.rs`'s, restated here because a
    /// record written twice from one state must not produce a commit the second time.
    #[test]
    fn two_records_of_one_state_are_byte_identical() {
        assert_eq!(opened().to_yaml().unwrap(), opened().to_yaml().unwrap());
    }

    #[test]
    fn a_record_round_trips() {
        let r = opened();
        assert_eq!(parsed(&r.to_yaml().unwrap()).unwrap(), r);
    }

    /// A record written before the baseline was held still reads, and its bytes do not change
    /// when it is written back: an older record needs no migration.
    #[test]
    fn a_record_without_a_baseline_round_trips_without_one() {
        let mut older = opened();
        older.input.baseline = None;
        let text = older.to_yaml().unwrap();
        assert!(!text.contains("baseline"), "{text}");
        let read = parsed(&text).unwrap();
        assert_eq!(read, older);
        assert_eq!(read.to_yaml().unwrap(), text);
    }

    /// The other direction: a reader that does not know a field reads past it, which is what an
    /// older binary does with `baseline`. [`refuse_unknown_keys`] is what keeps it in a rewrite.
    #[test]
    fn a_field_this_binary_does_not_know_is_read_past() {
        let text = opened()
            .to_yaml()
            .unwrap()
            .replace("  baseline: main\n", "  baseline: main\n  from_later: x\n");
        assert!(text.contains("from_later"), "{text}");
        assert_eq!(parsed(&text).unwrap(), opened());
    }

    /// #3431: every key this binary writes is one it knows, and each other key is named by where
    /// it stands. A key it wrote and did not know would stop its own second run.
    #[test]
    fn an_unknown_key_is_named_at_each_level_and_a_known_one_is_not() {
        let mut full = opened();
        full.plan = Some(vec!["low-flow".into(), "travel-tier".into()]);
        for step in ["low-flow", "travel-tier"] {
            full.completed.push(Step {
                step: step.into(),
                outcome: "ran".into(),
                commit: Some("abc1234".into()),
            });
        }
        let ours = full.to_yaml().unwrap();
        assert_eq!(unknown_keys("a record", &ours).unwrap().refuse(), Ok(()));

        let mut held: Value = yidam_core::yaml::from_str(&ours).unwrap();
        held["owner"] = Value::Null;
        held["input"]["seed"] = 7.into();
        held["completed"][1]["host"] = "h".into();
        let text = yidam_core::yaml::to_string(&held).unwrap();
        assert_eq!(parsed(&text).unwrap(), full, "it is read all the same");
        let said = unknown_keys("a record", &text).unwrap().refuse();
        let said = said.unwrap_err().to_string();
        assert!(
            said.starts_with("a record holds ")
                && said.contains(": `completed.host`, `input.seed`, `owner`."),
            "{said}"
        );
    }

    /// The whole point of the record, in three lines: a phase that has never run and a phase
    /// whose run finished are both healthy, and one that stopped partway is not.
    #[test]
    fn a_plan_with_a_step_left_is_interrupted_and_nothing_else_is() {
        let mut r = opened();
        assert_eq!(r.state(), "active", "no plan resolved yet");

        r.plan = Some(vec!["low-flow".into(), "travel-tier".into()]);
        assert_eq!(r.state(), "interrupted");

        r.completed.push(Step {
            step: "low-flow".into(),
            outcome: "ran".into(),
            commit: Some("abc1234".into()),
        });
        assert_eq!(r.state(), "interrupted", "one of two is still partway");

        r.completed.push(Step {
            step: "travel-tier".into(),
            outcome: "skipped".into(),
            commit: None,
        });
        assert_eq!(r.state(), "active");
        assert!(r.remaining().is_empty());
    }

    /// A record never claims settlement, however complete its plan — see [`Record::state`].
    #[test]
    fn a_record_cannot_report_itself_settled() {
        let mut r = opened();
        r.plan = Some(vec!["low-flow".into()]);
        r.completed.push(Step {
            step: "low-flow".into(),
            outcome: "ran".into(),
            commit: None,
        });
        assert_eq!(r.state(), "active");
        assert_ne!(r.state(), "settled");
    }

    #[test]
    fn revision_skew_is_the_comparison_and_absence_is_a_value() {
        assert_eq!(opened().revision_skew(Some(2)), None);
        assert_eq!(opened().revision_skew(Some(3)), Some((Some(2), Some(3))));
        assert_eq!(opened().revision_skew(None), Some((Some(2), None)));

        let mut no_kuten = opened();
        no_kuten.input.kuten = None;
        no_kuten.input.kuten_revision = None;
        assert_eq!(no_kuten.revision_skew(None), None, "held none, opened none");
        assert_eq!(no_kuten.revision_skew(Some(2)), Some((None, Some(2))));
    }

    /// One record per phase however the ref that names it is spelled.
    #[test]
    fn a_slug_is_the_last_segment_local_or_remote() {
        assert_eq!(slug_of("phase/outcome-axis"), "outcome-axis");
        assert_eq!(slug_of("origin/phase/outcome-axis"), "outcome-axis");
        assert_eq!(slug_of("outcome-axis"), "outcome-axis");
    }

    #[test]
    fn the_record_path_is_one_file_per_phase() {
        assert_eq!(path("outcome-axis"), ".yidam/phases/outcome-axis.yml");
    }

    /// Absence is the supported state — every phase in every repository predates this record
    /// (RFC-0028 §3, *"refs without run records exist forever"*) — and malformation must cost
    /// the row its record rather than the table its run.
    #[test]
    fn an_unparseable_record_is_no_record() {
        assert!(parsed("«").is_err());
        assert!(parsed("format_version: 1\nphase: x\n").is_err());
    }

    /// **Every member of the roster is something some code path emits.**
    ///
    /// `REF_STATES` is what `report.schema.json` is held to, and it stopped being what one
    /// function returns: `interrupted` comes from the phase record, which knows a run resolved
    /// a plan and did not finish it, and no ref's shape can say that. The schema comparison
    /// alone therefore no longer closes the loop — it would agree with a roster naming a state
    /// nothing produces, which is the *"branch nobody can take"* half of the rule
    /// [`crate::git::REF_STATES`] documents.
    ///
    /// Two producers, and the assertion is over sets, so a member with no producer and a
    /// producer emitting something unlisted are both failures rather than coincidences.
    #[test]
    fn every_state_on_the_roster_has_a_producer() {
        use crate::git::{REF_DERIVED_STATES, REF_STATES};

        let mut record = Record::opened(
            "outcome-axis",
            "Investigation",
            Input {
                commit: "a".repeat(40),
                baseline: None,
                manifest_sha256: String::new(),
                config_sha256: String::new(),
                kuten: None,
                kuten_revision: None,
            },
        );
        let mut emitted: Vec<&str> = REF_DERIVED_STATES.to_vec();
        emitted.push(record.state());
        record.plan = Some(vec!["low-flow".into(), "travel-tier".into()]);
        emitted.push(record.state());
        for step in ["low-flow", "travel-tier"] {
            record.completed.push(Step {
                step: step.into(),
                outcome: "ran".into(),
                commit: None,
            });
        }
        emitted.push(record.state());
        emitted.sort_unstable();
        emitted.dedup();

        let mut roster = REF_STATES;
        roster.sort_unstable();
        assert_eq!(
            emitted, roster,
            "REF_STATES and the states its two producers emit disagree. A member nothing emits \
             is a branch nobody can take; a state emitted and not listed is a report a \
             validating consumer rejects."
        );

        // And the split is a partition rather than an overlap, which is what makes
        // `every_state_ref_state_returns_is_on_the_roster` (in `git/mod.rs`) a complete check
        // of its half.
        assert!(
            REF_DERIVED_STATES.iter().all(|s| REF_STATES.contains(s)),
            "a ref-derived state is missing from the roster the schema is held to"
        );
    }
}
