//! The `AGENTS.md` declaration block: the text `yidam kuten` writes, from a declaration and
//! the profile it names.
//!
//! Rendering is a pure function of the two, so it lives beside them rather than beside the
//! command that puts it in a file. The command reads, renders by calling down, and writes.

use std::fmt::Write as _;

use crate::kuten;

/// Render the block from a declaration, or from the absence of one.
///
/// Takes the two documents rather than a root so the rendering is testable without a
/// repository — and so the no-kuten arm, which is every repository today, is exercised by
/// the same function that renders the held one.
pub fn render_block(
    declaration: Option<&kuten::Declaration>,
    profile: Option<&kuten::Profile>,
) -> String {
    let (Some(declaration), Some(profile)) = (declaration, profile) else {
        return "_This repository holds no kuten._ That is a supported state: the loop runs on \
                the template's own defaults, and nothing here declares what the work is aimed \
                at. `yidam kuten check` reports it and exits zero."
            .to_string();
    };

    // A colon, not a full stop. Every profile's `gloss:` is a sentence fragment in the
    // profile's own words and opens lower-case — the shipped one is "the corpus grows through
    // sustained inquiry — questions opened, and settled" — so a full stop in front of it
    // renders as a typo in the one document an agent reads at session start.
    let mut out = format!(
        "**This corpus's practice is `{}`, at revision {}:** {}\n",
        profile.name,
        declaration.revision,
        stopped(&profile.gloss)
    );
    if declaration.revision != profile.revision {
        let _ = write!(
            out,
            "\n> The vendored profile is at revision {}, and the decision record names {}. \
             Re-vendor, or record a superseding decision.\n",
            profile.revision, declaration.revision
        );
    }
    out.push('\n');
    if let Some(phases) = &profile.phases {
        let _ = writeln!(
            out,
            "- **Phases** — {}. Between {} of commits settle one.",
            phases.types.join(", "),
            share_band(phases.commit_share)
        );
    }
    // No **Shape** line: the `classes` bands were retired at revision 2 (#692), because both
    // measured how old a repository is. An agent reading this at session start was being told
    // its corpus's stage as though it were its practice.
    if let Some(vocabulary) = &profile.vocabulary {
        let _ = writeln!(
            out,
            "- **Vocabulary** — {} verbs, and between {} of commits outside them.",
            vocabulary.verbs.len(),
            share_band(vocabulary.off_vocabulary_share)
        );
    }
    if let Some(object) = &profile.object {
        // The direction, and the consequence a reader needs in the same breath. An
        // `authored` corpus is what every history-derived surface already assumes; a
        // `projected` one is the state that made those surfaces answer nothing, and saying
        // only the word would leave the reader to re-derive what it means (RFC-0028 §6).
        let _ = writeln!(
            out,
            "- **Object** — {}, so its history is {}.",
            object.direction.describe(),
            match object.direction {
                kuten::Direction::Authored => "the record",
                kuten::Direction::Projected =>
                    "the project's and not the corpus's: `replay`, `--at`, `log --epistemic` \
                     and the residence clocks do not apply",
            }
        );
    }
    if let Some(pressure) = &profile.question_pressure {
        let _ = writeln!(
            out,
            "- **Questions** — this practice presses toward {} ones. It creates the pressure \
             and authors nothing.",
            pressure.kind.name()
        );
    }
    if let Some(rubric) = &profile.rubric {
        // **The block, and not `check`.** The criteria are read by `yidam score <range>`,
        // which is not a corpus-wide report and has no place in one: `check` measures a
        // repository's whole history against declared bands, and a contribution score is
        // about a range somebody chose. What the block owes the reader is *which* criteria
        // the next session will be read against — before the session, where an agent meets
        // it — so the slot's reader is `block`.
        let _ = writeln!(
            out,
            "- **Contribution** — a session's work is read against {}. `yidam score <range>` \
             reports one row each, with the evidence, and no overall number.",
            list(&criteria_glosses(&rubric.criteria))
        );
    }
    out.push_str(
        "\nIt narrows the loop and may not widen the model, and it binds nobody: divergence \
         from it is a question for a person, not a defect. Ask `yidam kuten check`.",
    );
    out
}

/// Each declared criterion as `` `id` (what it reads) ``.
///
/// The gloss comes from [`crate::score::Criterion`] rather than from the profile: a corpus
/// declares *which* criteria it is read against, and what each one computes is the binary's
/// answer, not a per-corpus one. A criterion this binary does not implement is named as such
/// rather than dropped — the same reading `score` gives it.
fn criteria_glosses(criteria: &[String]) -> Vec<String> {
    criteria
        .iter()
        .map(|id| match crate::score::Criterion::from_id(id) {
            Some(c) => format!("`{id}` ({})", c.gloss()),
            None => format!("`{id}` (declared here and not implemented by this binary)"),
        })
        .collect()
}

/// `a`, `a and b`, `a, b and c` — an English list, because this renders into prose.
fn list(items: &[String]) -> String {
    match items {
        [] => "no criteria at all".to_string(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A share band in the `AGENTS.md` block's prose voice — `12% and 27%`, joined by "between".
///
/// The percents come from [`kuten::percent_band`] rather than from a second `{:.0}%` here, so
/// the block and `check`'s table cannot come to quote one band two ways. The same band was
/// rendering four different ways across the shipped surfaces before #696.
fn share_band(b: kuten::Band) -> String {
    kuten::percent_band(b).replace('–', " and ")
}

/// A profile's `gloss:` with a terminal stop, added only if it wrote none.
///
/// One answer, because both surfaces that quote a gloss — the `AGENTS.md` block and the
/// decision record `adopt` writes — join it to a sentence of their own, and a gloss is
/// written as a fragment. Two copies of "add a period unless there is one" is how the two
/// documents come to punctuate the same sentence differently.
pub(crate) fn stopped(gloss: &str) -> String {
    let gloss = gloss.trim();
    if gloss.is_empty() || gloss.ends_with(['.', '!', '?']) {
        gloss.to_string()
    } else {
        format!("{gloss}.")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::kuten::{Declaration, Profile};

    /// A gloss is a fragment, and both surfaces that quote one join it to a sentence.
    #[test]
    fn a_gloss_is_stopped_once_and_never_twice() {
        assert_eq!(stopped("questions opened"), "questions opened.");
        assert_eq!(stopped("questions opened."), "questions opened.");
        assert_eq!(stopped("  spaced  "), "spaced.");
        assert_eq!(stopped(""), "");
    }

    pub(crate) fn profile() -> Profile {
        Profile::parse(
            "kuten: inquiry\nrevision: 1\ngloss: questions opened, and settled\n\
             phases:\n  types: [Investigation, Extraction]\n  commit_share: {low: 0.12, high: 0.27}\n\
             vocabulary:\n  verbs: [establish, open]\n  off_vocabulary_share: {low: 0.0, high: 0.02}\n\
             classes:\n  nodes_per_commit: {low: 0.50, high: 1.12}\n  median_node_lines: {low: 35, high: 62}\n\
             object:\n  direction: authored\n\
             question_pressure:\n  kind: epistemic\n\
             rubric:\n  criteria: [register, landing, questions]\n",
        )
        .unwrap()
    }

    fn declaration(revision: u32) -> Declaration {
        Declaration::parse(&format!("kuten: inquiry\nrevision: {revision}\n")).unwrap()
    }

    #[test]
    fn the_block_names_the_practice_and_the_revision() {
        let text = render_block(Some(&declaration(1)), Some(&profile()));
        assert!(text.contains("`inquiry`"), "{text}");
        assert!(text.contains("revision 1"), "{text}");
        assert!(text.contains("Investigation"), "{text}");
        assert!(text.contains("binds nobody"), "{text}");
    }

    /// The two slots A3 populates reach the document the agent actually reads. A declaration
    /// nothing in the loop reads is this epic's own diagnosed failure aimed at its centre.
    #[test]
    fn the_block_names_the_direction_and_the_pressure() {
        let text = render_block(Some(&declaration(1)), Some(&profile()));
        assert!(text.contains("authored in git"), "{text}");
        assert!(text.contains("epistemic"), "{text}");

        let projected =
            Profile::parse("kuten: mirror\nrevision: 1\nobject:\n  direction: projected\n")
                .unwrap();
        let text = render_block(Some(&declaration(1)), Some(&projected));
        assert!(text.contains("projected from its object"), "{text}");
        assert!(
            text.contains("do not apply"),
            "a projected corpus's reader is told which surfaces stop answering: {text}"
        );
    }

    /// **The `rubric` slot's only reader.** The criteria have to reach the document an agent
    /// meets at session start, and they have to arrive glossed: a bare list of three words is
    /// a declaration nobody can act on, which is a surface with no consumer wearing one.
    #[test]
    fn the_block_names_each_criterion_and_what_it_reads() {
        let text = render_block(Some(&declaration(1)), Some(&profile()));
        for c in crate::score::Criterion::ALL {
            assert!(text.contains(c.id()), "`{}` missing from {text}", c.id());
            assert!(
                text.contains(c.gloss()),
                "`{}` arrives unglossed: {text}",
                c.id()
            );
        }
        assert!(text.contains("yidam score"), "{text}");
        assert!(
            text.contains("no overall number"),
            "the block must not read as a score somebody passes: {text}"
        );
    }

    /// A criterion the profile declares and this binary does not implement is named as such.
    /// Dropping it would make a newer profile's declaration silently invisible.
    #[test]
    fn a_criterion_the_binary_does_not_implement_is_named_in_the_block() {
        let newer =
            Profile::parse("kuten: inquiry\nrevision: 1\nrubric:\n  criteria: [sourcing]\n")
                .unwrap();
        let text = render_block(Some(&declaration(1)), Some(&newer));
        assert!(text.contains("`sourcing`"), "{text}");
        assert!(text.contains("not implemented by this binary"), "{text}");
    }

    /// The arm every repository is in today, and it must read as a state rather than a fault.
    #[test]
    fn the_block_reports_no_kuten_as_a_supported_state() {
        let text = render_block(None, None);
        assert!(text.contains("supported state"), "{text}");
    }

    /// A re-vendor that moved the profile under a decision record is the confound A0's own
    /// correction was about. The block says so where the agent reads it.
    #[test]
    fn the_block_annotates_a_revision_it_cannot_compare_across() {
        let text = render_block(Some(&declaration(2)), Some(&profile()));
        assert!(text.contains("superseding decision"), "{text}");
    }
}
