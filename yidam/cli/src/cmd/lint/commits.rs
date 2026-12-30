//! Checking the git log against the closed commit vocabulary in `prelude/GRAPH.md`.
//!
//! Separate from the corpus checks because it reads a different thing — history rather
//! than working tree — and because a repository can be perfectly well-formed and still
//! have an illegible log. That is the failure this catches, and it is invisible to every
//! other check here.

use yidam_core::git::is_recognized_verb;

use crate::git::subjects::{
    autosquash_prefix, is_merge, reverted_subject, split_scope, verb_of, Subject,
};
use crate::kuten::{Registers, Touch};

use super::model::{Check, CheckSpec, Severity, Violation};

pub const UNRECOGNIZED_VERB: CheckSpec = CheckSpec {
    id: "unrecognized-verb",
    title: "Commit outside the closed vocabulary",
    severity: Severity::Warn,
    rationale: "The commit vocabulary in GRAPH.md is what makes the epistemic/operational split \
         recoverable by anything other than a person reading all of it. An open vocabulary \
         decays into one verb per commit: a repository derived from this template ran ~60 \
         distinct leading words across 100 commits, each evocative and collectively \
         useless. Reported rather than gated, because history cannot be rewritten to fix it. \
         Nor can it be blessed away: the baseline records error-severity checks only, so a \
         pre-vocabulary log keeps reporting. Read the findings as a guide to what to write \
         next, not as a list to clear.",
};

/// [`UNRECOGNIZED_VERB`] where git could not read the commits of `range` (#3138).
pub(super) fn unread(range: Option<&str>, why: &anyhow::Error) -> Check {
    let detail = format!(
        "git could not be asked for these commits, so no verb was checked against the \
         vocabulary: {why}"
    );
    let said = Violation::new(range.unwrap_or("HEAD"), detail);
    Check::new(&UNRECOGNIZED_VERB, vec![said])
}

/// The corpus vocabulary, checked against the commits the corpus register governs.
///
/// # The register scopes recognition and never classification
///
/// RFC-0028 §4 decided arm (b): the filter sits here, before [`is_recognized_verb`], and
/// `classify_commit` is untouched. Classification stays one total function everywhere — a
/// `feat:` on the artifact is Epistemic to `log`, to the three SDKs and to the Dafny proof
/// alike — and only *jurisdiction* differs. A register-aware classifier would be
/// corpus-relative, and a corpus-relative parity function cannot be pinned by fixtures of the
/// shape `(hash, message) → (kind, verb, subject)`, which is what the parity surface is.
///
/// The harm lives in this report and nowhere else. A0 reported **40** off-vocabulary commits
/// in one derived repository and **75** in another touching no corpus file at all — `feat:`,
/// `fix:`, `test:` on the artifact, every one reported here as a corpus-vocabulary violation,
/// which it is not. Re-measured 2026-09-06 with this code, declaring every top-level path but
/// `.yidam/` as the object: **30** of matt-huffman's 132 and **72** of
/// ohio-education-funding's 211. The gap is method — `--name-only` lists nothing for a merge,
/// so a merge cannot be counted as artifact-only here, and 92 of matt-huffman's are merges.
///
/// # What is *not* filtered
///
/// Only [`Touch::ObjectOnly`]. A commit spanning both registers is corpus work that also
/// touched the artifact, and it stays governed; a commit with no paths at all stays governed
/// for the reason [`Touch::None`] gives. So a repository declaring no object reports exactly
/// what it reported before this parameter existed — [`Registers::corpus_only`] puts every
/// path in the corpus and no commit can reach `ObjectOnly`.
pub fn unrecognized_verb(subjects: &[Subject], registers: &Registers) -> Check {
    let violations = subjects
        .iter()
        .filter(|s| !is_merge(&s.text, s.parents))
        .filter(|s| registers.touch(&s.paths) != Touch::ObjectOnly)
        .filter_map(|s| {
            // A revert is judged by the subject it reverts (#1518). A reverted merge had two
            // parents when it was written, so git's merge subject inside the quotes is git's.
            match reverted_subject(&s.text) {
                (_, false) => Some((s, s.verb.clone(), None)),
                (inner, true) if is_merge(inner, 2) => None,
                (inner, true) => Some((s, verb_of(inner), Some(inner))),
            }
        })
        .filter(|(_, verb, _)| !is_recognized_verb(verb))
        .map(|(s, verb, reverted)| {
            let short = &s.hash[..s.hash.len().min(8)];
            let text = reverted.unwrap_or(&s.text);
            let wrapper = if reverted.is_some() {
                "the subject this reverts: "
            } else {
                ""
            };
            // The hash is already the node; repeating it here would print it twice.
            //
            // Three details rather than two (#673). A verb wearing a scope is off the
            // vocabulary for the same reason as a coinage and is *not the same mistake*:
            // the author reached for a verb that exists and spelled it in a form GRAPH.md
            // forbids, so the repair is typographic and the finding can say what it is.
            // `check_subject` has told a caller this since the contract froze `scope-suffix`
            // as its own rule; the gate reading the same history said only "not in the
            // vocabulary", which sends a reader hunting for a verb that is already correct.
            //
            // Recognition itself does not move, and nothing here may make it: the suffixed
            // commit is still counted off-vocabulary, exactly as `split_scope`'s contract
            // requires. What changes is only what the finding *says*.
            let detail = if let Some(marker) = autosquash_prefix(text) {
                format!(
                    "{wrapper}`{}` is git's autosquash marker and this commit landed \
                     unsquashed — `git rebase --autosquash` folds it into its target",
                    marker.trim_end()
                )
            } else if verb.is_empty() {
                format!("{wrapper}no `verb: ` prefix — {:?}", truncate(text))
            } else if let Some((base, scope)) =
                split_scope(&verb).filter(|(base, _)| is_recognized_verb(base))
            {
                format!(
                    "{wrapper}`{verb}` is `{base}` wearing a conventional-commits scope, which \
                     GRAPH.md forbids — write `{base}: {scope} …`"
                )
            } else {
                format!("{wrapper}`{verb}` is not in the vocabulary")
            };
            // Identified by commit, not by file: history is immutable, so a baselined
            // entry here stays put and the ratchet gates only what is authored next.
            Violation::new(short, detail)
        })
        .collect();
    Check::new(&UNRECOGNIZED_VERB, violations)
}

fn truncate(s: &str) -> String {
    if s.chars().count() <= 50 {
        return s.to_string();
    }
    format!("{}…", s.chars().take(49).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::subjects::parse_records;

    /// The check as every repository declaring no object runs it.
    fn unrecognized_verb(subjects: &[Subject]) -> Check {
        super::unrecognized_verb(subjects, &Registers::corpus_only())
    }

    /// An ordinary single-parent commit, touching one corpus file.
    fn subj(hash: &str, text: &str) -> Subject {
        merge_subj(hash, text, 1)
    }

    /// The same commit, touching the paths given.
    fn touching(hash: &str, text: &str, paths: &[&str]) -> Subject {
        Subject {
            paths: paths.iter().map(|p| p.to_string()).collect(),
            ..subj(hash, text)
        }
    }

    fn merge_subj(hash: &str, text: &str, parents: usize) -> Subject {
        Subject {
            paths: vec![".yidam/corpus/node.md".to_string()],
            hash: hash.to_string(),
            verb: verb_of(text),
            text: text.to_string(),
            parents,
            body: String::new(),
        }
    }

    #[test]
    fn vocabulary_verbs_pass() {
        let s = vec![
            subj("aaaaaaaa", "establish: confounding as a corpus concept"),
            subj("bbbbbbbb", "extract: 14 permit fields from document Y"),
            subj("cccccccc", "phase: the local half settles"),
        ];
        assert!(unrecognized_verb(&s).passed());
    }

    #[test]
    fn an_invented_verb_is_reported_with_its_hash() {
        let s = vec![subj(
            "deadbeef",
            "viewport: charts that cannot draw a number",
        )];
        let c = unrecognized_verb(&s);
        assert_eq!(c.violations.len(), 1);
        assert_eq!(c.violations[0].node, "deadbeef");
        assert!(c.violations[0].detail.contains("viewport"));
    }

    #[test]
    fn a_subject_with_no_verb_is_reported() {
        let s = vec![subj("deadbeef", "just some words")];
        let c = unrecognized_verb(&s);
        assert_eq!(c.violations.len(), 1);
        assert!(
            c.violations[0].detail.contains("no `verb: ` prefix"),
            "{}",
            c.violations[0].detail
        );
    }

    /// #1518: `git revert` writes the wrapper, and the subject inside it is what is judged.
    #[test]
    fn a_revert_is_judged_by_the_subject_it_reverts() {
        let s = vec![
            subj("aaaaaaaa", "Revert \"establish: a node\""),
            subj("bbbbbbbb", "Reapply \"establish: a node\""),
            subj("cccccccc", "Revert \"Revert \"establish: a node\"\""),
            subj("dddddddd", "Revert \"Merge branch 'x'\""),
        ];
        assert!(unrecognized_verb(&s).passed());
        // The wrapper is no way past the vocabulary.
        for text in ["Revert \"wip\"", "Reapply \"tweak: things\""] {
            let c = unrecognized_verb(&[subj("eeeeeeee", text)]);
            assert_eq!(c.violations.len(), 1, "{text}");
            assert!(
                c.violations[0]
                    .detail
                    .starts_with("the subject this reverts: "),
                "{}",
                c.violations[0].detail
            );
        }
        // Authored, not generated: no opening quote.
        let s = vec![subj("ffffffff", "Revert the cache change")];
        assert_eq!(unrecognized_verb(&s).violations.len(), 1);
    }

    /// #1518: an autosquash marker in history landed unsquashed, and the finding says so.
    #[test]
    fn an_autosquash_marker_in_history_is_reported_as_unsquashed() {
        for (marker, text) in [
            ("fixup!", "fixup! establish: a node"),
            ("squash!", "squash! establish: a node"),
            ("amend!", "amend! establish: a node"),
        ] {
            let c = unrecognized_verb(&[subj("deadbeef", text)]);
            assert_eq!(c.violations.len(), 1, "{text}");
            let d = &c.violations[0].detail;
            assert!(d.contains(&format!("`{marker}`")), "{d}");
            assert!(d.contains("git rebase --autosquash"), "{d}");
        }
    }

    #[test]
    fn git_generated_merge_subjects_are_exempt() {
        // git authors these; there is no verb to choose. Every one was produced by running
        // the invocation against git 2.50.1 rather than recalled — the form this list used
        // to carry, a bare `Merge <ref>`, is not among them because git does not write it.
        let s = vec![
            merge_subj("aaaaaaaa", "Merge branch 'phase/outcome-axis'", 2),
            merge_subj("bbbbbbbb", "Merge pull request #12 from x/y", 2),
            merge_subj("cccccccc", "Merge remote-tracking branch 'origin/main'", 2),
            merge_subj("dddddddd", "Merge tag 'cli/v0.10.0'", 2),
            merge_subj("eeeeeeee", "Merge commit '21ae014f6097d4a97027be9c1ea0'", 2),
            merge_subj("ffffffff", "Merge branches 'one' and 'two'", 3),
        ];
        assert!(unrecognized_verb(&s).passed());
    }

    /// #671: the same act, typed two ways, landed on opposite sides of the check.
    ///
    /// Both of these are authored — git writes `Merge branch 'rigpa/x'` for
    /// `git merge rigpa/x`, never the bare ref — so neither may be exempt. The assertion
    /// that matters is that they agree with each other; which side they agree on is the
    /// separate question the enumeration answers.
    #[test]
    fn capitalisation_does_not_decide_whether_a_merge_is_checked() {
        let capital = vec![merge_subj("aaaaaaaa", "Merge rigpa/electoral-purpose", 2)];
        let lower = vec![merge_subj(
            "bbbbbbbb",
            "merge rigpa/electoral-purpose — the settled baseline",
            2,
        )];

        assert_eq!(
            unrecognized_verb(&capital).violations.len(),
            unrecognized_verb(&lower).violations.len(),
            "one capital letter changed whether the same act costs a finding"
        );
        assert!(!unrecognized_verb(&capital).passed());
    }

    /// #673: a valid verb wearing a scope is still off the vocabulary, and the finding now
    /// says which mistake it is.
    ///
    /// The two halves are asserted together on purpose. Softening recognition is the one
    /// repair `split_scope`'s contract forbids — it is what A0's extraction script did by
    /// accident — so a test that only checked the wording would keep passing through
    /// exactly the regression that matters.
    #[test]
    fn a_suffixed_verb_is_named_as_one_and_still_counted() {
        let s = vec![subj(
            "aaaaaaaa",
            "phase(a-flat-grant): the factor stopped fitting",
        )];
        let c = unrecognized_verb(&s);

        assert_eq!(c.violations.len(), 1, "recognition moved; it must not");
        let d = &c.violations[0].detail;
        assert!(d.contains("`phase`"), "does not name the base verb: {d}");
        assert!(
            d.contains("phase: a-flat-grant"),
            "does not give the repair: {d}"
        );
    }

    /// A coinage keeps the older wording: there is no base verb to point at, so advice of
    /// the form "write `corpus: …`" would be recommending a second verb that is also not in
    /// the list.
    #[test]
    fn a_coined_verb_wearing_a_scope_is_not_called_a_suffix_mistake() {
        let s = vec![subj("aaaaaaaa", "corpus(ohio): the appropriation rows")];
        let c = unrecognized_verb(&s);

        assert_eq!(c.violations.len(), 1);
        assert!(
            c.violations[0].detail.contains("is not in the vocabulary"),
            "{}",
            c.violations[0].detail
        );
    }

    /// The narrowing must not hand out exemptions to authored subjects that merely open
    /// with a generated form's first word.
    #[test]
    fn an_authored_subject_resembling_a_generated_one_is_still_checked() {
        for text in [
            "Merge tagging notes into the phase record",
            "Merge branching strategy — two threads, one baseline",
            "Merge commits from the auditor's fork by hand",
        ] {
            let s = vec![merge_subj("aaaaaaaa", text, 2)];
            assert!(
                !unrecognized_verb(&s).passed(),
                "exempted an authored subject: {text}"
            );
        }
    }

    #[test]
    fn an_authored_merge_subject_is_checked_like_any_other() {
        // `git merge -m "adopt: …"` is the prescribed form: a merge is a synthesis event
        // and deserves a verb. Exempting it would stop checking the commits where two
        // inquiry threads join, which is where the check earns its keep.
        let ok = vec![merge_subj(
            "aaaaaaaa",
            "adopt: the baseline after electoral-purpose",
            2,
        )];
        assert!(unrecognized_verb(&ok).passed());

        let bad = vec![merge_subj("bbbbbbbb", "lift: the baseline forward", 2)];
        let c = unrecognized_verb(&bad);
        assert_eq!(c.violations.len(), 1);
        assert!(c.violations[0].detail.contains("lift"));
    }

    #[test]
    fn a_single_parent_commit_named_merge_is_not_exempt() {
        // Parent count is half the test precisely so that an ordinary commit cannot buy
        // exemption by starting its subject with the word.
        let s = vec![subj("deadbeef", "Merge the two threads by hand")];
        assert!(!unrecognized_verb(&s).passed());
    }

    #[test]
    fn the_collective_verbs_pass() {
        let s = vec![
            subj(
                "aaaaaaaa",
                "resolve: the maneuver class, redefined documentarily",
            ),
            subj("bbbbbbbb", "adopt: the baseline after maneuver-class"),
            subj(
                "cccccccc",
                "scope: the whole commission swept — one member of five",
            ),
        ];
        assert!(unrecognized_verb(&s).passed());
    }

    #[test]
    fn the_check_warns_rather_than_gates() {
        // History is immutable; failing on it would wedge every existing repository shut.
        assert_eq!(unrecognized_verb(&[]).severity, Severity::Warn);
    }

    #[test]
    fn a_long_subject_is_truncated_in_the_detail() {
        let long = "x".repeat(200);
        let s = vec![subj("deadbeef", &long)];
        let c = unrecognized_verb(&s);
        assert!(c.violations[0].detail.len() < 120);
    }

    /// The test a subject-only reader cannot pass: the subject is well-formed, so every
    /// check that reads the subject is satisfied, and only the body says a section is
    /// missing.
    #[test]
    fn a_well_formed_subject_does_not_hide_a_missing_section() {
        let out = "\0aaaaaaaa\0p\0resolve: which permit fields\0\
                   ## What was resolved\n\nThe permit fields.\n\n\
                   ## What changed\n\nFourteen became twelve.\n\0\n\
                   .yidam/corpus/p.md\0";
        let s = parse_records(out.split_terminator('\0').map(str::to_string).collect());
        assert!(unrecognized_verb(&s).passed(), "the subject is well-formed");
        let sections = s[0].sections();
        assert_eq!(sections["What was resolved"], "The permit fields.");
        assert_eq!(sections["What changed"], "Fourteen became twelve.");
        assert!(!sections.contains_key("What remains open"));
    }

    // -- the registers --------------------------------------------------------------

    /// A repository that declares `web/` and `crates/` as its object.
    fn object_coupled() -> Registers {
        Registers::of_globs(vec!["web/**".into(), "crates/**".into()])
    }

    /// **G7** — a commit touching no corpus path is not a vocabulary finding.
    ///
    /// This is the defect, and its size is measured rather than supposed: **40**
    /// off-vocabulary commits in matt-huffman and **75** in ohio-education-funding touch no
    /// corpus file at all. `feat:` on the artifact was reported as a corpus-vocabulary
    /// violation, which it is not.
    #[test]
    fn a_commit_touching_only_the_object_is_not_a_vocabulary_finding() {
        let s = vec![
            touching("aaaaaaaa", "feat: add dark mode", &["web/app.tsx"]),
            touching(
                "bbbbbbbb",
                "test: cover pagination",
                &["crates/x/src/lib.rs"],
            ),
        ];
        assert!(super::unrecognized_verb(&s, &object_coupled()).passed());
        // And the same two commits are findings in a repository that declares no object,
        // so the silence is the declaration's doing and not the subject's.
        assert_eq!(unrecognized_verb(&s).violations.len(), 2);
    }

    /// The corpus half is untouched: `establish:` on the corpus passes and an invented verb
    /// on the corpus is still reported, in the very same repository.
    #[test]
    fn the_corpus_register_is_checked_exactly_as_before() {
        let r = object_coupled();
        let ok = vec![touching(
            "aaaaaaaa",
            "establish: confounding as a corpus concept",
            &[".yidam/corpus/confounding.md"],
        )];
        assert!(super::unrecognized_verb(&ok, &r).passed());

        let bad = vec![touching(
            "bbbbbbbb",
            "viewport: charts that cannot draw a number",
            &[".yidam/corpus/charts.md"],
        )];
        let c = super::unrecognized_verb(&bad, &r);
        assert_eq!(c.violations.len(), 1);
        assert_eq!(c.violations[0].node, "bbbbbbbb");
    }

    /// RFC-0062 §2.2: `paths = ["**"]` cannot silence the corpus. A commit touching only
    /// `.yidam/` stays a corpus commit and its verb is still checked; one touching only
    /// other paths is the object's.
    #[test]
    fn a_glob_over_everything_still_checks_a_corpus_commit() {
        let r = Registers::of_globs(vec!["**".into()]);
        let s = vec![
            touching(
                "aaaaaaaa",
                "viewport: charts that cannot draw a number",
                &[".yidam/corpus/charts.md"],
            ),
            touching("bbbbbbbb", "feat: add dark mode", &["web/app.tsx"]),
        ];
        let c = super::unrecognized_verb(&s, &r);
        assert_eq!(c.violations.len(), 1, "{:?}", c.violations);
        assert_eq!(c.violations[0].node, "aaaaaaaa");
    }

    /// A commit spanning both registers is corpus work that also touched the artifact, and
    /// the corpus register governs it. **The mixed-register conduct finding is #643's**, on a
    /// measurement showing it would raise ~710 findings across six corpora that are already
    /// 100% vocabulary-conformant — most often on `regen`, the export act whose job is to
    /// cross the registers. Nothing new is reported here.
    #[test]
    fn a_commit_spanning_both_registers_is_governed_by_the_corpus() {
        let r = object_coupled();
        let s = vec![touching(
            "aaaaaaaa",
            "feat: add dark mode",
            &["web/app.tsx", ".yidam/corpus/theme.md"],
        )];
        let c = super::unrecognized_verb(&s, &r);
        assert_eq!(c.violations.len(), 1, "the corpus register governs it");
        assert!(c.violations[0].detail.contains("feat"));
        // …and it is one finding, not two. No conduct rule fires here.
        assert_eq!(c.violations[0].node, "aaaaaaaa");
    }

    /// **G8** — a commit with no paths is governed by the corpus register.
    ///
    /// `git log --name-only` lists nothing for a merge, so an authored merge — `git merge -m
    /// "lift: …"`, the form the vocabulary asks for — reaches the check with an empty path
    /// list. Absence of evidence is not a declaration of jurisdiction. Reading it as
    /// `ObjectOnly` would silence the verb check on exactly the commits where two inquiry
    /// threads join.
    #[test]
    fn a_commit_with_no_paths_is_governed_by_the_corpus_register() {
        let r = object_coupled();
        assert_eq!(r.touch(&[]), Touch::None);

        let authored_merge = Subject {
            paths: vec![],
            ..merge_subj("aaaaaaaa", "lift: the baseline forward", 2)
        };
        let c = super::unrecognized_verb(&[authored_merge], &r);
        assert_eq!(c.violations.len(), 1, "an authored merge is still checked");
        assert!(c.violations[0].detail.contains("lift"));

        // A git-generated merge subject stays exempt for the reason it always was — nobody
        // chose its verb — and not because it has no paths.
        let generated = Subject {
            paths: vec![],
            ..merge_subj("bbbbbbbb", "Merge branch 'phase/outcome-axis'", 2)
        };
        assert!(super::unrecognized_verb(&[generated], &r).passed());
    }

    /// **G9** — a repository declaring no object reports byte-identically to today.
    ///
    /// The population covers every shape the register split can see: a corpus path, an
    /// artifact-looking path, both together, and none at all. Under
    /// [`Registers::corpus_only`] every one of them is corpus work, so the expected list is
    /// what the check produced before it took a register at all — hard-coded here rather
    /// than recomputed, because a recomputed expectation moves with the mutation.
    #[test]
    fn a_repository_declaring_no_object_reports_what_it_always_did() {
        let s = vec![
            touching("aaaaaaaa", "feat: add dark mode", &["web/app.tsx"]),
            touching(
                "bbbbbbbb",
                "extract: 14 permit fields",
                &[".yidam/corpus/p.md"],
            ),
            touching(
                "cccccccc",
                "viewport: charts",
                &["web/x.tsx", ".yidam/corpus/c.md"],
            ),
            Subject {
                paths: vec![],
                ..subj("dddddddd", "just some words")
            },
            touching(
                "eeeeeeee",
                "test: cover pagination",
                &["crates/x/src/lib.rs"],
            ),
        ];
        let got: Vec<(String, String)> = unrecognized_verb(&s)
            .violations
            .into_iter()
            .map(|v| (v.node, v.detail))
            .collect();
        assert_eq!(
            got,
            vec![
                (
                    "aaaaaaaa".to_string(),
                    "`feat` is not in the vocabulary".to_string()
                ),
                (
                    "cccccccc".to_string(),
                    "`viewport` is not in the vocabulary".to_string()
                ),
                (
                    "dddddddd".to_string(),
                    "no `verb: ` prefix — \"just some words\"".to_string()
                ),
                (
                    "eeeeeeee".to_string(),
                    "`test` is not in the vocabulary".to_string()
                ),
            ]
        );
    }
}
