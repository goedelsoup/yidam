//! What a check says when git could not be asked (#2703, #3106).
//!
//! A git call that failed used to be read as an empty answer, and empty is what a clean corpus
//! gives. So the failure reaches the function that builds each audit, and the audit carries
//! [`reason`] to the check that reports it. The rule holds for each group of checks and not for
//! each check: one of a group names what was not read, and the others say nothing of it.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Error, Result};

use crate::cmd::sangha::Resolution;

/// A failure as a finding can carry it: the subcommand and git's own words.
///
/// The runner's error names the whole invocation, which holds the absolute path of the
/// corpus. A finding's text is written into the baseline, where that path would differ on
/// every machine. Where git died of an earlier failure, as a partial clone does when it cannot
/// fetch, the last thing it said is the one about this call.
pub(crate) fn said(call: &str, why: &Error) -> Error {
    let root = why.root_cause().to_string();
    let words = root
        .split_once(" failed: ")
        .map_or(root.as_str(), |(_, w)| w)
        .trim();
    let last = words.rfind("\nfatal: ").map_or(words, |at| &words[at..]);
    anyhow::anyhow!("`git {call}` failed: {}", last.trim())
}

/// Why a check could not read what it asks about, on one line, or `None` where there was nothing
/// to ask about.
///
/// Outside a repository, and in one with no commit yet, git fails at everything and every
/// record is a draft. That is not a failure to report. It is asked only once a call has failed,
/// so a repository git reads pays nothing for it.
pub(crate) fn reason(root: &Path, why: &Error) -> Option<String> {
    match has_history(root) {
        Ok(false) => None,
        Ok(true) | Err(_) => Some(crate::yaml_text::one_line(&format!("{why:#}"))),
    }
}

/// What a call read, for a caller that has nowhere but an error to say why it could not.
///
/// Where there was nothing to ask about the answer is the empty one, as [`reason`] has it.
pub(crate) fn asked<T: Default>(root: &Path, read: Result<T>) -> Result<T> {
    read.or_else(|why| match reason(root, &why) {
        Some(why) => Err(anyhow::anyhow!(why)),
        None => Ok(T::default()),
    })
}

/// The inquiry branches, or why git could not list them.
pub(crate) fn phase_refs(root: &Path) -> Result<Vec<crate::git::PhaseRef>> {
    let read = crate::git::read_phase_refs(root).map_err(|why| said("for-each-ref", &why));
    asked(root, read)
}

/// [`crate::git::history_is_whole`], or why git could not say.
///
/// A repository git refuses reads there as one with no whole history, which is what a thin
/// clone is. Asked only where it did, so a whole clone pays nothing for the difference.
pub(crate) fn history_is_whole(root: &Path) -> Result<bool> {
    if crate::git::history_is_whole(root) {
        return Ok(true);
    }
    let head = crate::git::names_commit(root, "HEAD").map_err(|why| said("rev-parse", &why));
    asked(root, head).map(|_| false)
}

/// Every tracked path under `root`, or why git could not list them.
pub(crate) fn tracked(root: &Path) -> Result<Vec<String>> {
    let listed = crate::git::Git::new(root).arg("ls-files").nul_fields();
    listed.map_err(|why| said("ls-files", &why))
}

/// Whether there is a history to ask about: a repository whose `HEAD` names a commit.
///
/// A repository git refuses to open is an error and not one with no history. A checkout another
/// user owns is that (`detected dubious ownership`), which a job in a container meets.
fn has_history(root: &Path) -> Result<bool> {
    match crate::git::names_commit(root, "HEAD") {
        // Only where git looked and found no repository. A `.git` file that points at one which
        // is gone says `not a git repository: <path>`, and that is a failure.
        Err(why) if why.to_string().contains("not a git repository (or any") => Ok(false),
        said => said,
    }
}

/// The seats the working tree names, by branch: each registry row, and each tip a record read.
///
/// For when git cannot list the branches themselves, so that a report has something to name.
pub(super) fn seats(root: &Path, records: &[Resolution]) -> Vec<String> {
    let registry = crate::paths::yidam_sangha_dir(root).join("electors.md");
    let registry = std::fs::read_to_string(registry).unwrap_or_default();
    let registered = crate::cmd::sangha::parse_electors(&registry)
        .into_iter()
        .map(|row| row.branch);
    let read = records
        .iter()
        .flat_map(|r| &r.tips)
        .map(|tip| tip.split('@').next().unwrap_or(tip).to_string());
    let branches: BTreeSet<String> = registered
        .chain(read)
        .filter(|branch| branch.starts_with("ma/"))
        .collect();
    branches.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::cmd::lint::{baseline, bless, run_checks, run_entries, Check, Options, Severity};
    use crate::corpus::Overlay;
    use crate::git::fixture::{commit, git, git_out, init, lose, write};

    const REGISTRY: &str = ".yidam/sangha/electors.md";
    const PROTOCOL: &str = ".yidam/sangha/PROTOCOL.md";
    const RECORD: &str = ".yidam/sangha/resolutions/e.md";
    const COMMITMENTS: &str = ".yidam/sangha/commitments/auditor.md";
    const NODE: &str = ".yidam/corpus/concept/a.yml";
    const RECEIPT: &str = ".yidam/runs/elector/auditor.yml";

    fn concept(links: &str) -> String {
        format!("class: concept\nlabel: A\ndescription: A.\n{links}")
    }

    fn holds(positions: &[&str]) -> String {
        let items: String = positions
            .iter()
            .map(|p| format!("- a ground: [x](../positions/{p})\n"))
            .collect();
        format!("# Commitments\n\n## What this seat holds\n\n{items}\n## What this seat has withdrawn\n")
    }

    /// A corpus running a sangha, with one finding under every check that reads git: a
    /// resolution that asserts an edge no tip holds, states the wrong independence and leaves
    /// out its rounds, and a seat whose receipt, key and commitments each disagree with the
    /// record.
    fn sangha() -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        write(root, ".yidam/corpus/concept.ont.yml", "class: concept\n");
        write(root, NODE, &concept(""));
        write(
            root,
            ".yidam/corpus/concept/b.yml",
            &concept("").replace("A.", "B."),
        );
        write(
            root,
            REGISTRY,
            "| Name | Branch | Role | Kind | Model | Version | Config | Covers | Key |\n\
             |---|---|---|---|---|---|---|---|---|\n\
             | `auditor` | `ma/auditor` | Audits. | agent | `m1` | `1` | `c0ffee0` | all | \
             ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAA1 |\n",
        );
        write(root, PROTOCOL, "```\nevolution: <name>\nrounds: <n>\n```\n");
        for p in ["auditor-a.md", "auditor-b.md"] {
            write(
                root,
                &format!(".yidam/sangha/positions/{p}"),
                "# A position\n",
            );
        }
        commit(root, "genesis: a corpus and its sangha");

        git(root, &["switch", "-q", "-c", "ma/auditor"]);
        write(root, RECEIPT, "model: m2\nversion: '1'\nconfig: c0ffee0\n");
        write(root, COMMITMENTS, &holds(&["auditor-a.md", "auditor-b.md"]));
        commit(root, "open: auditor holds two grounds");
        write(root, COMMITMENTS, &holds(&["auditor-a.md"]));
        commit(root, "revise: auditor drops one");
        let tip = git_out(root, &["rev-parse", "--short", "HEAD"]);
        git(root, &["switch", "-q", "main"]);

        write(
            root,
            NODE,
            &concept("links:\n  - target: b.yml\n    relationship: rests-on\n"),
        );
        write(
            root,
            RECORD,
            &format!(
                "---\nevolution: e\ndate: 2026-01-02\nindependence: shared-configuration\n\
                 tips:\n  - ma/auditor@{tip}\n---\n\n## What remains open\n\nNothing.\n"
            ),
        );
        commit(root, "synthesize: e");
        tmp
    }

    /// The checks that ask git about the sangha or about an orphan's age, and no others: the
    /// whole roster is a second a run.
    fn asking_git(root: &Path) -> Vec<Check> {
        run_entries(root, &Options::default(), &Overlay::default(), |id| {
            id.starts_with("elector-") || id.starts_with("resolution-") || id == "orphan-in"
        })
    }

    /// Every finding of one check, as `severity node: detail`.
    fn findings(root: &Path, id: &str) -> Vec<String> {
        let all = asking_git(root);
        let check = all.iter().find(|c| c.id == id).unwrap();
        check
            .violations
            .iter()
            .map(|v| format!("{:?} {}: {}", check.severity_of(v), v.node, v.detail))
            .collect()
    }

    /// The one finding `id` has, which says that git did not answer and names the call.
    #[track_caller]
    fn not_read(root: &Path, id: &str, severity: Severity, node: &str, call: &str) {
        let found = findings(root, id);
        assert_eq!(found.len(), 1, "{id}: {found:#?}");
        let said = &found[0];
        assert!(
            said.starts_with(&format!("{severity:?} {node}: ")),
            "{said}"
        );
        assert!(said.contains("git could not be asked"), "{said}");
        assert!(said.contains(&format!("`git {call}` failed: ")), "{said}");
        assert!(!said.contains('\n'), "one line: {said:?}");
    }

    /// What each check says of [`sangha`] while git answers, so that a silence below is one
    /// the failure made.
    #[test]
    fn every_check_here_has_a_finding_while_git_answers() {
        let tmp = sangha();
        for id in [
            "resolution-scope-unheld",
            "resolution-deliberation-unrecorded",
            "resolution-independence-mismatch",
            "elector-receipt-disagrees",
            "elector-signature-unverified",
            "elector-commitment-vanished",
            "elector-baseline-undeclared",
        ] {
            let found = findings(tmp.path(), id);
            assert_eq!(found.len(), 1, "{id}: {found:#?}");
            assert!(!found[0].contains("git could not"), "{found:#?}");
        }
        for id in [
            "resolution-scope-unverifiable",
            "elector-commitments-absent",
        ] {
            assert_eq!(findings(tmp.path(), id), Vec::<String>::new(), "{id}");
        }
    }

    /// The edge the resolution introduced is read from the node's blob. Lost, the blob read as
    /// a node with no edges, and no edge was introduced.
    #[test]
    fn a_node_git_cannot_read_is_not_one_with_no_edges() {
        let tmp = sangha();
        lose(tmp.path(), &format!("HEAD:{NODE}"));
        not_read(
            tmp.path(),
            "resolution-scope-unverifiable",
            Severity::Warn,
            RECORD,
            "cat-file",
        );
        assert!(findings(tmp.path(), "resolution-scope-unheld").is_empty());
    }

    /// The settled line needs each record's own text. The branch's history is whole here, so
    /// only the settlements went unread.
    #[test]
    fn a_settlement_git_cannot_read_leaves_the_branch_unread() {
        let tmp = sangha();
        lose(tmp.path(), &format!("HEAD:{RECORD}"));
        not_read(
            tmp.path(),
            "elector-baseline-undeclared",
            Severity::Info,
            "ma/auditor",
            "cat-file",
        );
    }

    /// A record that left out its rounds after the protocol asked is an Error. With the
    /// protocol's history unread it was told, at Warn, that nothing had asked.
    #[test]
    fn a_protocol_git_cannot_read_is_not_one_that_never_asked() {
        let tmp = sangha();
        let gates = findings(tmp.path(), "resolution-deliberation-unrecorded");
        assert!(gates[0].starts_with("Error "), "{gates:?}");
        lose(tmp.path(), &format!("HEAD:{PROTOCOL}"));
        not_read(
            tmp.path(),
            "resolution-deliberation-unrecorded",
            Severity::Warn,
            RECORD,
            "log",
        );
    }

    /// The second half of the same reading: what came after the commit that asked.
    #[test]
    fn a_history_git_cannot_read_after_the_ask_is_not_an_empty_one() {
        let tmp = sangha();
        lose(tmp.path(), "HEAD:.yidam/sangha/resolutions");
        not_read(
            tmp.path(),
            "resolution-deliberation-unrecorded",
            Severity::Warn,
            RECORD,
            "log",
        );
    }

    /// The registry is there at the tip and git cannot read it. The check said the tip names
    /// no commit in this clone, which is false.
    #[test]
    fn a_registry_git_cannot_read_is_not_a_commit_the_clone_lacks() {
        let tmp = sangha();
        lose(tmp.path(), &format!("ma/auditor:{REGISTRY}"));
        not_read(
            tmp.path(),
            "resolution-independence-mismatch",
            Severity::Info,
            RECORD,
            "rev-list",
        );
    }

    /// `cat-file` says `missing` of a receipt that was never written and of one it cannot read,
    /// so the tree is asked which it was: a lost blob, a lost tree, and a blob that is there and
    /// is not an object.
    #[test]
    fn a_receipt_git_cannot_read_is_not_a_seat_with_none() {
        let unread = |root: &Path, call| {
            not_read(
                root,
                "elector-receipt-disagrees",
                Severity::Warn,
                "ma/auditor",
                call,
            );
        };
        let blob = format!("ma/auditor:{RECEIPT}");
        for lost in [&blob, "ma/auditor^{tree}"] {
            let tmp = sangha();
            lose(tmp.path(), lost);
            unread(tmp.path(), "rev-list");
        }
        let tmp = sangha();
        let oid = git_out(tmp.path(), &["rev-parse", &blob]);
        lose(tmp.path(), &blob);
        write(
            tmp.path(),
            &format!(".git/objects/{}/{}", &oid[..2], &oid[2..]),
            "not an object",
        );
        unread(tmp.path(), "cat-file");
    }

    /// A receipt the seat had and took away. The tip's tree says it is not there, and the
    /// commits before it, which would say that it was, are not asked.
    #[test]
    fn a_receipt_the_seat_removed_is_not_one_git_cannot_read() {
        let tmp = sangha();
        let root = tmp.path();
        git(root, &["switch", "-q", "ma/auditor"]);
        // Rewritten first, so that no other tip read here holds the one that is gone.
        write(root, RECEIPT, "model: m3\n");
        commit(root, "revise: the receipt");
        std::fs::remove_file(root.join(RECEIPT)).unwrap();
        commit(root, "retract: the receipt");
        git(root, &["switch", "-q", "main"]);
        for v in findings(root, "elector-receipt-disagrees") {
            assert!(!v.contains("git could not"), "{v}");
        }
    }

    /// A branch that git lists and whose commit it cannot find. `rev-parse --quiet` exits 1,
    /// as it does for a name that is not there, but this name was just listed.
    #[test]
    fn a_listed_branch_whose_commit_is_gone_is_not_one_with_no_receipt() {
        let tmp = sangha();
        lose(tmp.path(), "ma/auditor");
        for (id, severity, call) in [
            ("elector-receipt-disagrees", Severity::Warn, "rev-parse"),
            ("elector-commitments-absent", Severity::Info, "log"),
        ] {
            not_read(tmp.path(), id, severity, "ma/auditor", call);
        }
    }

    /// A ground that vanished is found by reading each revision. One revision unread, and the
    /// ground was never seen to be held.
    #[test]
    fn a_commitments_file_git_cannot_read_is_not_one_that_lost_nothing() {
        let tmp = sangha();
        lose(tmp.path(), &format!("ma/auditor~:{COMMITMENTS}"));
        not_read(
            tmp.path(),
            "elector-commitments-absent",
            Severity::Info,
            "ma/auditor",
            "rev-list",
        );
        assert!(findings(tmp.path(), "elector-commitment-vanished").is_empty());
    }

    /// No branch can be listed, so the seats are named from the registry and the records.
    /// Each of these read as a repository with no elector branch, and passed.
    #[test]
    fn branches_git_cannot_list_are_not_no_branches() {
        let tmp = sangha();
        write(tmp.path(), ".git/packed-refs", "garbage\n");
        for (id, severity) in [
            ("elector-baseline-undeclared", Severity::Info),
            ("elector-receipt-disagrees", Severity::Warn),
            ("elector-commitments-absent", Severity::Info),
            ("elector-signature-unverified", Severity::Warn),
        ] {
            not_read(tmp.path(), id, severity, "ma/auditor", "for-each-ref");
        }
    }

    /// An orphan is dated by replaying the history. Unread, it was dated from what was left of
    /// the replay, or not dated and nothing said why.
    #[test]
    fn an_orphan_whose_history_git_cannot_read_says_it_is_not_dated() {
        for (lost, call) in [
            (format!("HEAD~:{NODE}"), "cat-file"),
            ("HEAD~^{tree}".to_string(), "log"),
        ] {
            let tmp = sangha();
            let root = tmp.path();
            let orphan = |root| {
                let found = findings(root, "orphan-in");
                assert_eq!(found.len(), 1, "{found:#?}");
                found[0].clone()
            };
            assert!(orphan(root).contains("uncited since 2026-01-01, 2 commit(s)"));
            lose(root, &lost);
            let said = orphan(root);
            assert!(said.contains("git could not be asked how long"), "{said}");
            assert!(said.contains(&format!("`git {call}` failed: ")), "{said}");
            assert!(!said.contains("uncited since"), "{said}");
        }
    }

    /// Where a `lint` runs with no history to ask about, or with a thin one, nothing here is
    /// reported as a failure.
    #[test]
    fn a_thin_clone_and_a_directory_with_no_history_are_not_failures() {
        let quiet = |root: &Path, what: &str| {
            for c in asking_git(root) {
                for v in &c.violations {
                    assert!(
                        !v.detail.contains("git could not"),
                        "{what}: {} {v:?}",
                        c.id
                    );
                }
            }
        };
        let tmp = sangha();
        let root = tmp.path();
        git(root, &["config", "uploadpack.allowFilter", "true"]);
        git(root, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
        let url = format!("file://{}", root.display());
        for shape in [
            &["--depth", "1"][..],
            &["--depth", "1", "--no-single-branch"],
            &["--depth", "2", "--no-single-branch"],
            &["--single-branch"],
            &["--no-single-branch"],
            &["--filter=blob:none"],
        ] {
            let thin = tempfile::TempDir::new().unwrap();
            let mut args = vec!["clone", "-q", "--branch", "main"];
            args.extend_from_slice(shape);
            args.extend_from_slice(&[&url, "."]);
            git(thin.path(), &args);
            quiet(thin.path(), &format!("{shape:?}"));
        }
        std::fs::remove_dir_all(root.join(".git")).unwrap();
        quiet(root, "no repository");
        init(root);
        quiet(root, "no commit yet");
    }

    /// The layout a CI job has: a checkout with `filter: blob:none` whose remote it can no
    /// longer read. Every blob but `HEAD`'s has to be fetched, and none can be.
    #[test]
    fn a_partial_clone_cut_off_from_its_remote_is_not_a_clean_one() {
        let tmp = sangha();
        let origin = tmp.path();
        git(origin, &["config", "uploadpack.allowFilter", "true"]);
        let url = format!("file://{}", origin.display());
        let clone = tempfile::TempDir::new().unwrap();
        let root = clone.path();
        git(root, &["clone", "-q", "--filter=blob:none", &url, "."]);
        git(root, &["config", "remote.origin.url", "file:///nowhere"]);
        for (id, severity, node, call) in [
            (
                "resolution-scope-unverifiable",
                Severity::Warn,
                RECORD,
                "cat-file",
            ),
            (
                "elector-receipt-disagrees",
                Severity::Warn,
                "ma/auditor",
                "cat-file",
            ),
            (
                "elector-commitments-absent",
                Severity::Info,
                "ma/auditor",
                "cat-file",
            ),
        ] {
            not_read(root, id, severity, node, call);
            // What git said of the remote before it gave up on the object is left out: it holds
            // a path that differs on every machine.
            let said = &findings(root, id)[0];
            assert!(!said.contains("nowhere"), "{said}");
        }
    }

    /// The last thing git said, where it died of an earlier failure.
    #[test]
    fn only_the_last_failure_is_told() {
        let heard = "fatal: '/nowhere' is no repository\nfatal: Could not read.\n\nPlease \
                     look.\nfatal: could not fetch 1d73 from promisor remote\n";
        assert_eq!(
            super::said("cat-file", &anyhow::anyhow!(heard)).to_string(),
            "`git cat-file` failed: fatal: could not fetch 1d73 from promisor remote"
        );
    }

    /// With no branch to list and a seat the registry has dropped, the record that read its tip
    /// still names it.
    #[test]
    fn a_seat_only_a_record_names_is_one_of_the_seats() {
        let tmp = sangha();
        let root = tmp.path();
        let records = crate::cmd::sangha::sangha_data(root).resolutions;
        std::fs::remove_file(root.join(REGISTRY)).unwrap();
        assert_eq!(super::seats(root, &records), ["ma/auditor"]);
        assert!(super::seats(root, &[]).is_empty());
    }

    /// The commit that asked may add records itself, and is read by a call of its own.
    #[test]
    fn a_commit_that_asked_and_git_cannot_read_is_not_one_that_added_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        init(root);
        write(root, ".yidam/corpus/concept.ont.yml", "class: concept\n");
        write(root, PROTOCOL, "```\nevolution: <name>\nrounds: <n>\n```\n");
        write(root, RECORD, "---\nevolution: e\ndate: 2026-01-02\n---\n");
        commit(root, "genesis: the protocol and a record");
        let asked = findings(root, "resolution-deliberation-unrecorded");
        assert!(asked[0].starts_with("Error "), "{asked:?}");
        lose(root, "HEAD:.yidam/sangha/resolutions");
        not_read(
            root,
            "resolution-deliberation-unrecorded",
            Severity::Warn,
            RECORD,
            "show",
        );
    }

    /// An entry past its time fails the gate, and the history is what says how long it stood.
    /// Unread, no entry was past its time.
    #[test]
    fn a_baseline_git_cannot_age_says_that_none_of_it_expired() {
        let tmp = sangha();
        let root = tmp.path();
        bless(root, &run_checks(root, &Options::default())).unwrap();
        let path = baseline::path(root);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("expire_after: 1\n{text}")).unwrap();
        let gate = || baseline::gate(root, &run_checks(root, &Options::default())).unwrap();
        assert!(!gate().diff.expired.is_empty());
        assert_eq!(gate().diff.unaged_line(), None);

        lose(root, "HEAD~^{tree}");
        let d = gate().diff;
        assert!(d.expired.is_empty());
        let said = d.unaged_line().unwrap();
        assert!(said.contains("`git log` failed: "), "{said}");

        // A baseline that sets no time to be held to has nothing to say of it.
        let timed = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, &text).unwrap();
        assert_eq!(gate().diff.unaged_line(), None);
        std::fs::write(&path, timed).unwrap();

        // Nor is one written without the clock it would have had.
        let before = std::fs::read_to_string(&path).unwrap();
        let refused = bless(root, &run_checks(root, &Options::default()));
        let why = refused.err().unwrap().to_string();
        assert!(why.contains("`git log` failed: "), "{why}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }
}
