//! The receipt — what ran, against what, producing which bytes.
//!
//! RFC-0023's sentence applied to execution: *a vault stores bytes, git stores the record of
//! them.* A receipt is that record for a computation rather than a fetch, and it is committed
//! in the same commit as the output it describes, so a tree that carries the bytes and one
//! that carries the account of them are the same tree.
//!
//! # `format_version` is here from the first commit
//!
//! Not added later, and the order is the whole point. A field added after release strands
//! every already-shipped producer: a consumer reading it crashes against the binary that
//! never wrote it, and the failure is at the reader, in a repository whose own CLI is fine.
//! `report.rs` states the same handshake for the report contract. This is the one for the
//! record format, and they are versioned separately because they change for different
//! reasons — a receipt field is a change to what a corpus commits, a report field is a change
//! to what a consumer parses.
//!
//! # No clock
//!
//! A receipt carries no timestamp. The commit it lands in has a committer date, which is the
//! real one; a second date written into the file would be the same fact recorded twice and
//! the only copy anyone could forge. It also makes a receipt a pure function of its input
//! state — which is what lets a re-run against an unchanged corpus produce a byte-identical
//! tree and therefore no commit at all, rather than an empty one per invocation.
//!
//! That is the general rule and not a special case (RFC-0052): a re-run against an unchanged
//! corpus lands no commit, and neither does a re-run against a changed one that produces the
//! same bytes. The second records itself in a note on the committed receipt — see
//! [`super::notes`] — whose date is a notes commit's, so no date is written into a file there
//! either.

use anyhow::{Context, Result};
use serde::Serialize;

use crate::capabilities::{Capability, Run};
use crate::record_format::{self, Answer, Newer};

/// The receipt record's version. Bumped when a consumer that understood the previous version
/// would mis-read this one — see the module doc for why it exists before any consumer does.
///
/// **2** added what produced the output — [`Receipt::model`], [`Receipt::version`],
/// [`Receipt::config`] and [`Receipt::image_digest`] (#475, amended 2026-09-30). Every one is
/// optional and skipped when absent, so the bump is additive: a v1 reader ([`Landed`], and
/// [`Receipt::committed_state`] before it) names the fields it reads and ignores the rest, and
/// the shipped 0.17.0 binary reading a v2 receipt was a test (`receipt_compat`), not a claim.
///
/// **3** takes [`Receipt::input_state`] over the JSON bytes of what it hashes, where 1 and 2
/// took it over the YAML emitter's (#991). The YAML library underneath changed, and its emitter
/// writes the same tree in different bytes, so a format-2 input state cannot be recomputed by
/// this binary. Not additive, and on purpose: a format-2 receipt is read as recorded under the
/// old format ([`Receipt::older_format`]) and re-recorded once by the next run, rather than
/// reported as a step whose inputs moved. JSON because its bytes are not a YAML library's to
/// change: the next emitter does not move the digest again.
pub const FORMAT_VERSION: u32 = 3;

/// One file, by repository-relative path and content digest.
///
/// `Deserialize` as well as `Serialize`, because a record format with no reader is the shape
/// #1028 was filed about: `.yidam/runs/` was written from the first commit and nothing but
/// [`Receipt::committed_state`]'s one field ever read it back. [`Receipt::landed`] is that
/// reader, and `doctor` is what asks.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct File {
    pub path: String,
    pub sha256: String,
}

/// The state a run was performed against.
///
/// RFC-0026 §1: *"a commit sha plus a digest over the config and manifest that governed it,
/// so **has this already run against this corpus** is an equality check rather than a
/// heuristic."* All three, so that an unchanged corpus read by an edited manifest is a
/// different input state and not a false match.
#[derive(Debug, Clone, Serialize)]
pub struct Input {
    /// The commit the step's inputs were materialized from. Never the working tree.
    pub commit: String,
    pub manifest_sha256: String,
    /// `.yidam/config.toml`'s digest, or the digest of nothing where there is no config.
    pub config_sha256: String,
    /// What the step declared it reads.
    pub reads: Vec<String>,
    /// What it was actually given — the declaration resolved against the commit.
    pub files: Vec<File>,
    /// The digest of the resolved corpus the step was handed, where it was handed one (#1080).
    ///
    /// **In the input state, and not only recorded here.** The document is a function of
    /// [`Self::files`] *and of the CLI's own parser and link resolver*, and the second half is
    /// in nothing else this digest covers. Without it, changing `resolve_target` would leave
    /// every committed answer looking fresh while the thing every calculator actually read had
    /// moved underneath it — which is the failure a receipt exists to make impossible, not a
    /// refinement of it.
    ///
    /// `None` for a step whose `reads` admit no corpus node. Skipped when absent so that a
    /// connector's receipt is the bytes it was before this field existed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_graph_sha256: Option<String>,
    /// The digest of the script a typed calculator applied, where the step is one (RFC-0042).
    ///
    /// **Redundant today, and here deliberately.** `validate_gluon` refuses a declaration whose
    /// `reads` do not cover its `.glu`, so the script is one of [`Self::files`] and its digest is
    /// already in the input state by that route. What this field buys is that the input state does
    /// not *depend* on that rule still being in place: a digest that is only right because a
    /// second check is enforcing it somewhere else is one a later relaxation of that check breaks
    /// in silence, and the thing it would break is every committed answer looking fresh while the
    /// program that produced it had changed.
    ///
    /// It also makes the receipt readable without resolving a glob. `resolved_graph_sha256` is
    /// here on the same argument one layer over — a run should state what it read, not only which
    /// bytes it read it from.
    ///
    /// `None` for the shell arm, where the program is an argv and the file it names is an input
    /// like any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script_sha256: Option<String>,
    /// The digest of the `$YIDAM_TABLES` document and of the declarations of the tables the step
    /// writes, where it reads or writes a declared table — see [`crate::table::input_digest`]
    /// (RFC-0059 §2.4).
    ///
    /// In the input state because the declarations are read from the catalog, which a step's
    /// `reads` rarely cover: without it, an edited `columns:` would leave the receipt looking
    /// fresh while the types the step was handed had moved. Skipped when absent, so a step that
    /// reads no declared table keeps the input state it had before the field existed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tables_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Receipt {
    pub format_version: u32,
    pub step: String,
    pub kind: &'static str,
    pub verb: String,
    /// The `run` as declared, so a reader can see what was invoked without the manifest.
    ///
    /// Serialized untagged, so an argv capability's receipt is the sequence it always was and a
    /// typed one's is the table the manifest holds — see [`Run`]. A receipt is a record of a
    /// declaration, and rewriting it into some third spelling would make the two files disagree
    /// about what ran.
    pub run: Run,
    /// The digest of everything that determines this result — see [`Receipt::input_state`].
    pub input_state: String,
    pub input: Input,
    /// What the step declared it writes.
    pub writes: Vec<String>,
    /// What it produced, by digest.
    pub outputs: Vec<File>,
    /// The model an elector ran, where the producer is one (#477).
    ///
    /// **The four fields below are what produced the output, not what it was produced from**,
    /// and none of them is in [`Self::input_state`]. That is the line: the input state decides
    /// whether a step has already run against this corpus, and a new binary or a new image is
    /// not a new corpus — folding them in would re-run every step at every upgrade and commit
    /// nothing but the upgrade. What they are for is the reader that asks *who answered*: the
    /// `elector-receipt-disagrees` lint compares them with the seat's registry row at the same
    /// tip (#477), and a receipt that did not say what ran leaves that comparison nothing to
    /// compare. They corroborate the row and never stand in for it: `independence:` is derived
    /// from the registry alone.
    ///
    /// Each is `None` where it does not apply, and absent from the YAML then, so a step that has
    /// none of them writes the bytes a v1 producer wrote but for the version line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The version of the program that produced the output, where yidam knows it: this binary's,
    /// for a step whose program is this binary — a built-in, or a typed calculator this binary
    /// interprets. `None` for a shell step, whose program is an argv yidam only launched. For an
    /// elector it is the model's version, as its dispatch declaration and registry row name it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The digest of the configuration the producer ran under, where it has one beyond the
    /// corpus config already in [`Input::config_sha256`] — an elector's (#477).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<String>,
    /// The content address of the container image a cluster pod ran, as `sha256:<hex>`.
    ///
    /// Only ever from a digest reference (`…@sha256:<hex>`) — see [`image_digest`]. A tag names
    /// whatever was pushed under it last, so recording one would be recording a claim that
    /// stops being true at the next push; a pod started from a tag records nothing here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_digest: Option<String>,
}

/// The digest an image reference pins, or `None` for a reference that does not pin one.
///
/// `registry/name@sha256:<64 hex>` gives `sha256:<64 hex>`; `registry/name:tag` gives `None`,
/// and so does anything after the `@` that is not a whole SHA-256 digest. The reference is the
/// one the pod was started from — Argo substitutes the same workflow parameter into the
/// container's `image` and into this argument — so no registry is asked and no tag is read.
pub fn image_digest(image: &str) -> Option<String> {
    let (_, digest) = image.rsplit_once('@')?;
    let hex = digest.strip_prefix("sha256:")?;
    (hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then(|| digest.to_string())
}

/// This binary's version, for a receipt whose producer is this binary.
pub fn this_version() -> Option<String> {
    Some(env!("CARGO_PKG_VERSION").to_string())
}

/// The part of a receipt that decides whether a run has already happened.
///
/// RFC-0026 §1 wants *"has this already run against this corpus"* to be an equality check
/// rather than a heuristic, and names the input state as a commit sha plus a digest over the
/// config and manifest. The commit sha is in the receipt and is deliberately **not** in this
/// digest, which was found by running the command twice.
///
/// A run advances the branch, so the second run of an unchanged corpus stands at a different
/// parent. Fold the parent into the identity and every invocation is a new input state, each
/// producing a commit whose only novelty is the sha of the one before it — a log of how often
/// somebody ran the command, growing without bound, of exactly the shape the no-op path
/// exists to prevent. What decides the answer is what the step read and what it declared, so
/// that is what is hashed. The commit sha stays in the receipt, where it says which corpus
/// commit these bytes were computed from, and that remains true across a re-run that changes
/// nothing.
#[derive(Serialize)]
struct Identity<'a> {
    kind: &'a str,
    verb: &'a str,
    run: &'a Run,
    manifest_sha256: &'a str,
    config_sha256: &'a str,
    reads: &'a [String],
    files: &'a [File],
    /// Absent for a step that was handed no resolved corpus, and absent rather than empty: a
    /// `None` and a digest-of-nothing are different histories, and serializing the second for
    /// the first would move every existing connector's input state for no reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved_graph_sha256: Option<&'a str>,
    /// The program, for the arm whose program is not in `run`. See [`Input::script_sha256`].
    #[serde(skip_serializing_if = "Option::is_none")]
    script_sha256: Option<&'a str>,
    /// The table declarations the step was handed. See [`Input::tables_sha256`].
    #[serde(skip_serializing_if = "Option::is_none")]
    tables_sha256: Option<&'a str>,
    writes: &'a [String],
}

impl Receipt {
    /// Where a step's receipt lives.
    ///
    /// One path per step rather than one per run: the series is the git history of this file,
    /// which is where a repository's series of anything already lives. A directory of
    /// per-run receipts would be a second, unreviewed history growing without bound beside
    /// the one that is reviewed.
    pub fn path(step: &str) -> String {
        format!(".yidam/runs/{step}.yml")
    }

    /// The digest a later run compares against, over everything that determines the result.
    ///
    /// Takes the declaration whole rather than field by field: every field of it is part of
    /// the identity, so a signature that enumerated them would have to be revisited — and
    /// silently could not be — each time a field is added. #472 added two, `after` and
    /// `ageing_days`, and neither needed a line here: both were in the input state the day
    /// they parsed, which is the property this signature exists for.
    pub fn input_state(
        cap: &Capability,
        manifest_sha256: &str,
        config_sha256: &str,
        files: &[File],
        resolved_graph_sha256: Option<&str>,
        script_sha256: Option<&str>,
        tables_sha256: Option<&str>,
    ) -> Result<String> {
        let id = Identity {
            kind: cap.kind.as_str(),
            verb: &cap.verb,
            run: &cap.run,
            manifest_sha256,
            config_sha256,
            reads: &cap.reads,
            files,
            resolved_graph_sha256,
            script_sha256,
            tables_sha256,
            writes: &cap.writes,
        };
        Ok(sha256(
            serde_json::to_string(&id)
                .context("serializing the input state")?
                .as_bytes(),
        ))
    }

    /// The committed receipt's format, where it is older than the one this binary hashes its
    /// input state in ([`FORMAT_VERSION`] 3).
    ///
    /// A format-2 input state was taken over another YAML emitter's bytes, so it cannot equal
    /// one taken here even when nothing the step reads has moved. Reporting that as moved inputs
    /// would be the wrong reason; this is the right one, and the run that follows re-records the
    /// receipt in the current format. A receipt with no `format_version` is older than any.
    /// `None` for a current receipt, for a later one ([`Self::newer`]), and for one that does not
    /// parse, which the readers already treat as never run.
    pub fn older_format(text: &str) -> Option<u32> {
        Self::landed(text)?.older_format()
    }

    /// The receipt at `file`, where a later yidam wrote it (#3281).
    ///
    /// Asked before anything else is read out of `text`. Its input state may be hashed another
    /// way, so neither *fresh* nor *moved* can be said of it, and a run that recorded the step
    /// again would drop what the later format added. So a command that would write it stops.
    pub(crate) fn newer(file: &str, text: &str) -> Option<Newer> {
        match record_format::yaml::<Landed>(file, text, FORMAT_VERSION) {
            Answer::Newer(newer) => Some(newer),
            Answer::Current(_) | Answer::Older(_) | Answer::Unreadable(_) => None,
        }
    }

    /// The digest of a typed calculator's program, out of the inputs the step resolved to.
    ///
    /// **From `files` rather than from the file, and both callers use this.** `validate_gluon`
    /// refuses a declaration whose `reads` do not cover its `.glu`, so the program is one of the
    /// resolved inputs and its digest has already been taken — by `run` out of the commit, by
    /// `doctor` out of the working tree. Digesting the file a second time here would give the two
    /// commands two answers about one step the moment the tree is dirty, and the symptom would be a
    /// typed calculator that `doctor` reports stale forever while `run` says it is up to date.
    ///
    /// That is #1080's lesson repeated one field along: the input state is only an equality check
    /// if every producer of it is the same function.
    ///
    /// `None` for the shell arm, and `None` for a typed one whose script is somehow not among its
    /// inputs — which `validate_gluon` has already refused, so it is the conservative answer to a
    /// question that cannot be asked rather than a case.
    pub fn script_sha256(cap: &Capability, files: &[File]) -> Option<String> {
        let (script, _) = cap.run.gluon()?;
        files
            .iter()
            .find(|f| f.path == script)
            .map(|f| f.sha256.clone())
    }

    /// The `input_state` of the receipt already committed at a parent, if there is one.
    ///
    /// Read as YAML rather than by line, and a receipt that does not parse answers `None` —
    /// which re-runs the step. Refusing instead would let one malformed committed file wedge
    /// a corpus out of its own pipeline, and re-running is idempotent by construction.
    pub fn committed_state(text: &str) -> Option<String> {
        #[derive(serde::Deserialize)]
        struct Landed {
            input_state: Option<String>,
        }
        yidam_core::yaml::from_str::<Landed>(text).ok()?.input_state
    }

    /// The parts of a committed receipt a reader outside the executor asks about.
    ///
    /// A narrow struct rather than [`Receipt`] itself, for the reason
    /// [`Self::committed_state`] reads one field: this is a *reader* of a format a producer
    /// owns, and one that deserialized the whole record would refuse a receipt written by a
    /// later yidam that added a field. What a reader needs is the input state, so it can say
    /// whether the answer still stands, and the outputs, so it can say whether the files on
    /// disk are the bytes that were recorded.
    ///
    /// `None` where the text does not parse as YAML at all, which is the same conservative
    /// answer [`Self::committed_state`] gives and for the same reason, and for a receipt in a
    /// later format, whose fields may not mean what these do. [`Self::newer`] tells the two apart.
    pub fn landed(text: &str) -> Option<Landed> {
        if Self::newer("", text).is_some() {
            return None;
        }
        yidam_core::yaml::from_str::<Landed>(text).ok()
    }

    /// Whether this receipt says what `committed` says, in every field a re-run may not move.
    ///
    /// RFC-0052 §2.2's third test. The fields left out are `input_state` and `input`: the
    /// input state, the head, and the digests of what was read, which are what a re-validation
    /// is expected to move. Everything else — `format_version`, `outputs`, `version`, `model`,
    /// `config`, `image_digest`, and the declaration — records what produced the output and
    /// which files it wrote, and a change to any of them is a receipt that is no longer true.
    ///
    /// The declaration is `writes`, which sits outside `input`, and `input.reads`, which sits
    /// inside it and is lifted out before `input` is dropped (#2074). `manifest_sha256` stays
    /// out: a manifest edit that leaves the declaration alone, a comment say, is a
    /// re-validation and not a change to what the receipt states.
    ///
    /// Compared as parsed YAML, so that a key order or a quoting choice is not a difference.
    /// A committed receipt that does not parse answers `false`, which commits, as now.
    pub fn reproduces(&self, committed: &str) -> bool {
        fn outside_input(mut v: yidam_core::yaml::Value) -> Option<yidam_core::yaml::Value> {
            let m = v.as_mapping_mut()?;
            m.remove("input_state");
            let reads = m
                .remove("input")
                .and_then(|i| i.as_mapping().and_then(|i| i.get("reads").cloned()));
            if let Some(reads) = reads {
                m.insert("declared_reads".into(), reads);
            }
            Some(v)
        }
        let Ok(ours) = yidam_core::yaml::to_value(self) else {
            return false;
        };
        let Ok(theirs) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(committed) else {
            return false;
        };
        match (outside_input(ours), outside_input(theirs)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }

    pub fn to_yaml(&self) -> Result<String> {
        yidam_core::yaml::to_string(self).context("serializing the receipt")
    }
}

/// A committed receipt, as a reader of it needs it. See [`Receipt::landed`].
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Landed {
    /// The record format it was written in. Absent only in a receipt no yidam wrote.
    #[serde(default)]
    pub format_version: Option<u32>,
    /// The digest of everything that determined the recorded result.
    #[serde(default)]
    pub input_state: Option<String>,
    /// What the step produced, by digest.
    #[serde(default)]
    pub outputs: Vec<File>,
    /// The part of [`Input`] a reader asks about: which commit the inputs came from.
    #[serde(default)]
    pub input: Option<LandedInput>,
}

impl Landed {
    /// See [`Receipt::older_format`].
    pub fn older_format(&self) -> Option<u32> {
        let v = self.format_version.unwrap_or(0);
        (v < FORMAT_VERSION).then_some(v)
    }

    /// Why this receipt does not stand, when the reason is its format rather than its inputs.
    pub fn older_format_because(&self) -> Option<String> {
        self.older_format().map(older_format_because)
    }
}

/// The reason a receipt recorded under an older format is stale, worded once for every reader.
pub fn older_format_because(v: u32) -> String {
    format!(
        "its receipt was recorded under receipt format {v}, whose input state this yidam cannot \
         recompute; the next run re-records it once in format {FORMAT_VERSION}"
    )
}

/// A committed receipt's `input`, as far as a reader needs it. See [`Landed`].
#[derive(Debug, Clone, serde::Deserialize)]
pub struct LandedInput {
    /// The full sha the step's inputs were materialized from.
    #[serde(default)]
    pub commit: Option<String>,
}

/// The digest every field above is written in. It is [`crate::deps::sha256_hex`], the one a
/// lock's hash and a table's input digest are written in, so the two cannot drift (#1867).
pub use crate::deps::sha256_hex as sha256;

#[cfg(test)]
mod tests {
    use super::*;

    fn capability() -> Capability {
        Capability {
            kind: crate::capabilities::Kind::Calculator,
            run: Run::Argv(vec!["sh".into(), "x.sh".into()]),
            reads: vec![".yidam/corpus/**".into()],
            writes: vec![".yidam/computed/**".into()],
            verb: "compute".into(),
            after: vec![],
            ageing_days: None,
            cluster: None,
            stamps_input_commit: vec![],
            pass_env: vec![],
            deadline_seconds: None,
        }
    }

    fn receipt() -> Receipt {
        Receipt {
            format_version: FORMAT_VERSION,
            step: "low-flow".into(),
            kind: "calculator",
            verb: "compute".into(),
            run: Run::Argv(vec!["sh".into(), "x.sh".into()]),
            input_state: Receipt::input_state(
                &capability(),
                &sha256(b"manifest"),
                &sha256(b""),
                &[File {
                    path: ".yidam/corpus/a.yml".into(),
                    sha256: sha256(b"a"),
                }],
                Some(&sha256(b"graph")),
                None,
                None,
            )
            .unwrap(),
            input: Input {
                commit: "a".repeat(40),
                manifest_sha256: sha256(b"manifest"),
                config_sha256: sha256(b""),
                reads: vec![".yidam/corpus/**".into()],
                files: vec![File {
                    path: ".yidam/corpus/a.yml".into(),
                    sha256: sha256(b"a"),
                }],
                resolved_graph_sha256: Some(sha256(b"graph")),
                script_sha256: None,
                tables_sha256: None,
            },
            writes: vec![".yidam/computed/**".into()],
            outputs: vec![File {
                path: ".yidam/computed/x.yml".into(),
                sha256: sha256(b"x"),
            }],
            model: None,
            version: None,
            config: None,
            image_digest: None,
        }
    }

    /// #2074: a narrowed `reads` over identical outputs is a receipt that no longer states
    /// the declaration, so it does not reproduce; a manifest edit that leaves `reads` alone,
    /// and a moved head or input state, still do (#1497).
    #[test]
    fn a_changed_reads_declaration_does_not_reproduce_the_committed_receipt() {
        let committed = receipt().to_yaml().unwrap();
        assert!(receipt().reproduces(&committed));

        let mut narrowed = receipt();
        narrowed.input.reads = vec![".yidam/corpus/a.yml".into()];
        assert!(!narrowed.reproduces(&committed), "reads narrowed");
        let mut widened = receipt();
        widened.input.reads.push("crates/**".into());
        assert!(!widened.reproduces(&committed), "reads widened");

        let mut revalidated = receipt();
        revalidated.input.commit = "b".repeat(40);
        revalidated.input.manifest_sha256 = sha256(b"manifest, comment edited");
        revalidated.input.files[0].sha256 = sha256(b"a2");
        revalidated.input_state = "moved".into();
        assert!(revalidated.reproduces(&committed), "a re-validation");
    }

    /// The bullet #471 states in the order it states it: from this first commit.
    #[test]
    fn a_receipt_carries_its_format_version() {
        let y = receipt().to_yaml().unwrap();
        assert!(
            y.starts_with(&format!("format_version: {FORMAT_VERSION}\n")),
            "{y}"
        );
    }

    /// Format 3's input state is the digest of these JSON bytes, written out here rather than
    /// produced by the code under test, so that no serializer change moves it unseen (#991).
    #[test]
    fn the_input_state_is_a_digest_of_json_bytes() {
        let json = format!(
            "{{\"kind\":\"calculator\",\"verb\":\"compute\",\"run\":[\"sh\",\"x.sh\"],\
             \"manifest_sha256\":\"{m}\",\"config_sha256\":\"{c}\",\
             \"reads\":[\".yidam/corpus/**\"],\
             \"files\":[{{\"path\":\".yidam/corpus/a.yml\",\"sha256\":\"{a}\"}}],\
             \"resolved_graph_sha256\":\"{g}\",\"writes\":[\".yidam/computed/**\"]}}",
            m = sha256(b"manifest"),
            c = sha256(b""),
            a = sha256(b"a"),
            g = sha256(b"graph"),
        );
        assert_eq!(receipt().input_state, sha256(json.as_bytes()));
    }

    /// A receipt older than format 3 is named as such, and the readers say so rather than
    /// comparing an input state they cannot recompute (#991). A later one is not older, and is
    /// not current either (#3281).
    #[test]
    fn a_receipt_before_format_3_is_an_older_format() {
        let current = receipt().to_yaml().unwrap();
        assert_eq!(Receipt::older_format(&current), None);
        let v2 = current.replacen("format_version: 3\n", "format_version: 2\n", 1);
        assert_ne!(v2, current);
        assert_eq!(Receipt::older_format(&v2), Some(2));
        // Its own input state is still read, so nothing but the format makes it stale.
        assert_eq!(Receipt::committed_state(&v2), Some(receipt().input_state));
        let none = current.replacen("format_version: 3\n", "", 1);
        assert_eq!(Receipt::older_format(&none), Some(0));
        let later = current.replacen("format_version: 3\n", "format_version: 4\n", 1);
        assert_eq!(Receipt::older_format(&later), None);
        let newer = Receipt::newer("r", &later).unwrap();
        assert_eq!((newer.found, newer.reads), (4, FORMAT_VERSION));
        assert!(Receipt::landed(&later).is_none());
        // Whatever else the later format changed.
        let changed = later.replacen("outputs:", "outputs: none\nonce:", 1);
        assert_ne!(changed, later);
        assert!(Receipt::newer("r", &changed).is_some());
        for held in [&current, &v2, &none] {
            assert!(Receipt::newer("r", held).is_none(), "{held}");
            assert!(Receipt::landed(held).is_some(), "{held}");
        }
        assert_eq!(Receipt::older_format("[: not yaml"), None);
        assert!(older_format_because(2).contains("receipt format 2"));
    }

    #[test]
    fn only_a_digest_reference_yields_an_image_digest() {
        let hex = "0123456789abcdef".repeat(4);
        assert_eq!(
            image_digest(&format!("ghcr.io/x/yidam@sha256:{hex}")),
            Some(format!("sha256:{hex}"))
        );
        assert_eq!(
            image_digest(&format!("ghcr.io/x/yidam:0.17.0@sha256:{hex}")),
            Some(format!("sha256:{hex}")),
            "a tag beside a digest is decoration; the digest is what the runtime pulls"
        );
        for tag in [
            "ghcr.io/x/yidam:latest",
            "ghcr.io/x/yidam",
            "localhost:5000/yidam:dev",
            "ghcr.io/x/yidam@sha256:abc",
            &format!("ghcr.io/x/yidam@sha512:{hex}{hex}"),
            &format!("ghcr.io/x/yidam@sha256:{}", hex.to_uppercase()),
        ] {
            assert_eq!(image_digest(tag), None, "{tag}");
        }
    }

    /// An absent v2 field is absent from the YAML, a present one is written, and the narrow
    /// readers a v1 binary shipped read a v2 receipt to the same answer. (They move no input
    /// state by construction: [`Receipt::input_state`] is not handed them.)
    #[test]
    fn the_producer_fields_are_written_when_present_and_read_past_by_the_narrow_readers() {
        let bare = receipt();
        let y = bare.to_yaml().unwrap();
        for key in ["model:", "version:", "config:", "image_digest:"] {
            assert!(
                !y.lines().any(|l| l.starts_with(key)),
                "an absent `{key}` was written:\n{y}"
            );
        }
        let mut full = receipt();
        full.model = Some("m".into());
        full.version = Some("v".into());
        full.config = Some("c".into());
        full.image_digest = Some("sha256:d".into());
        let y2 = full.to_yaml().unwrap();
        for key in [
            "model: m",
            "version: v",
            "config: c",
            "image_digest: sha256:d",
        ] {
            assert!(y2.lines().any(|l| l == key), "`{key}` is missing:\n{y2}");
        }
        let landed = Receipt::landed(&y2).expect("a v1 reader reads a v2 receipt");
        assert_eq!(
            landed.input_state.as_deref(),
            Some(bare.input_state.as_str())
        );
        assert_eq!(landed.outputs.len(), 1);
        assert_eq!(
            Receipt::committed_state(&y2).as_deref(),
            Some(bare.input_state.as_str())
        );
    }

    /// The property the absent clock buys, asserted rather than described.
    #[test]
    fn two_receipts_for_one_input_state_are_byte_identical() {
        assert_eq!(receipt().to_yaml().unwrap(), receipt().to_yaml().unwrap());
    }

    #[test]
    fn a_receipt_names_the_commit_it_was_computed_from() {
        let y = receipt().to_yaml().unwrap();
        assert!(y.contains(&"a".repeat(40)), "{y}");
    }

    /// The defect the digest was introduced for, asserted where it can be seen: two runs an
    /// unchanged corpus apart stand at different commits and have the same input state.
    #[test]
    fn the_input_state_does_not_move_when_only_the_parent_commit_does() {
        let mut later = receipt();
        later.input.commit = "b".repeat(40);
        assert_ne!(receipt().input.commit, later.input.commit);
        assert_eq!(receipt().input_state, later.input_state);
    }

    /// And it does move when what the step read does.
    #[test]
    fn the_input_state_moves_when_an_input_file_does() {
        let mut edited = receipt();
        edited.input.files[0].sha256 = sha256(b"edited");
        let restated = Receipt::input_state(
            &capability(),
            &edited.input.manifest_sha256,
            &edited.input.config_sha256,
            &edited.input.files,
            edited.input.resolved_graph_sha256.as_deref(),
            edited.input.script_sha256.as_deref(),
            None,
        )
        .unwrap();
        assert_ne!(receipt().input_state, restated);
    }

    #[test]
    fn a_committed_receipt_yields_its_input_state() {
        let r = receipt();
        assert_eq!(
            Receipt::committed_state(&r.to_yaml().unwrap()),
            Some(r.input_state)
        );
        assert_eq!(Receipt::committed_state("not: a receipt"), None);
        assert_eq!(Receipt::committed_state("«"), None);
    }

    /// A typed calculator, for the two assertions below.
    fn typed() -> (Capability, Vec<File>) {
        let cap = Capability {
            kind: crate::capabilities::Kind::Calculator,
            run: Run::Gluon {
                gluon: ".yidam/capabilities/x.glu".into(),
                calls: None,
            },
            reads: vec![".yidam/corpus/**".into(), ".yidam/capabilities/**".into()],
            writes: vec![".yidam/computed/**".into()],
            verb: "compute".into(),
            after: vec![],
            ageing_days: None,
            cluster: None,
            stamps_input_commit: vec![],
            pass_env: vec![],
            deadline_seconds: None,
        };
        let files = vec![
            File {
                path: ".yidam/capabilities/x.glu".into(),
                sha256: sha256(b"the script"),
            },
            File {
                path: ".yidam/corpus/a.yml".into(),
                sha256: sha256(b"a"),
            },
        ];
        (cap, files)
    }

    /// The program's digest is taken from the inputs, not from the file, and only for the arm whose
    /// program is not in `run`.
    ///
    /// The whole reason this is a function rather than two call sites: `run` and `doctor` resolve
    /// their inputs from different trees — a commit and the working tree — and a typed step whose
    /// digest each command took its own way would be reported stale forever by one of them.
    #[test]
    fn a_typed_step_takes_its_program_digest_from_its_resolved_inputs() {
        let (cap, files) = typed();
        assert_eq!(
            Receipt::script_sha256(&cap, &files),
            Some(sha256(b"the script"))
        );
        // The shell arm has no such field: its program is an argv, and the file that argv names is
        // an input like any other.
        assert_eq!(Receipt::script_sha256(&capability(), &files), None);
    }

    /// Editing a calculator re-runs it.
    ///
    /// The defect `script_sha256` is against, asserted where it can be seen. It holds twice over —
    /// the script is covered by `reads` so it is one of `files` too — and that redundancy is the
    /// point: the input state does not depend on the manifest rule that puts it there still being
    /// enforced somewhere else.
    #[test]
    fn the_input_state_moves_when_the_calculator_script_does() {
        let (cap, files) = typed();
        let before = Receipt::input_state(
            &cap,
            &sha256(b"manifest"),
            &sha256(b""),
            &files,
            None,
            Receipt::script_sha256(&cap, &files).as_deref(),
            None,
        )
        .unwrap();
        // Only the digest, and not the file list, so this asserts about the field rather than about
        // `files` carrying the same fact.
        let after = Receipt::input_state(
            &cap,
            &sha256(b"manifest"),
            &sha256(b""),
            &files,
            None,
            Some(&sha256(b"the script, revised")),
            None,
        )
        .unwrap();
        assert_ne!(before, after);
    }

    /// And a shell capability's input state is the bytes it was before the field existed.
    ///
    /// `skip_serializing_if` on both sides, for the reason `resolved_graph_sha256` states: a `None`
    /// and a digest-of-nothing are different histories, and serializing the second for the first
    /// would move every already-committed step's identity for no reason.
    #[test]
    fn the_new_field_does_not_move_a_shell_capabilitys_input_state() {
        let files = [File {
            path: ".yidam/corpus/a.yml".into(),
            sha256: sha256(b"a"),
        }];
        let state = Receipt::input_state(
            &capability(),
            &sha256(b"manifest"),
            &sha256(b""),
            &files,
            Some(&sha256(b"graph")),
            None,
            None,
        )
        .unwrap();
        assert_eq!(state, receipt().input_state);
        let y = receipt().to_yaml().unwrap();
        assert!(!y.contains("script_sha256"), "{y}");
    }

    #[test]
    fn the_receipt_path_is_one_file_per_step() {
        assert_eq!(Receipt::path("low-flow"), ".yidam/runs/low-flow.yml");
    }

    /// A receipt's fields are compared against digests an earlier binary wrote, and
    /// `table::input_digest` writes `input_state` through [`crate::deps::sha256_hex`] (#1635).
    /// [`sha256`] re-exports that function (#1867), so comparing the two would prove nothing.
    /// This pins the name a receipt is written through to the published vectors instead, so a
    /// body written here again, or the re-export pointed at another function, fails it only if
    /// it writes a different digest. Nothing holds that the name stays a re-export.
    #[test]
    fn the_receipt_digest_matches_the_published_vectors() {
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256("x".repeat(1000).as_bytes()),
            "44f8354494a5ba03ba1792a8d3e9c534c47a9181980fde7a3f44b06ef2ae7c7f"
        );
    }
}
