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

    // A colon, not a full stop, where there is a gloss to follow it. Every profile's `gloss:`
    // is a sentence fragment in the profile's own words and opens lower-case — the shipped one
    // is "the corpus grows through sustained inquiry — questions opened, and settled" — so a
    // full stop in front of it renders as a typo in the one document an agent reads at session
    // start. Where the profile writes no gloss the colon would end the line on nothing, so
    // the sentence ends at a full stop instead (#1897).
    let lead = format!(
        "This corpus's practice is `{}`, at revision {}",
        profile.name, declaration.revision
    );
    let mut out = format!("{}\n", practice_sentence(&lead, &profile.gloss, true));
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

/// A sentence that says which practice it is, then quotes the profile's gloss if there is one.
///
/// `lead` is the sentence up to the point where the gloss would follow. With a gloss it is
/// joined by a colon and the gloss is stopped once; with none, the sentence ends at a full
/// stop rather than at a colon with nothing after it. `bold` wraps the opening in `**`, the
/// way the `AGENTS.md` block does, with the colon or the stop inside the bold.
pub(crate) fn practice_sentence(lead: &str, gloss: &str, bold: bool) -> String {
    let gloss = stopped(gloss);
    match (gloss.is_empty(), bold) {
        (true, true) => format!("**{lead}.**"),
        (true, false) => format!("{lead}."),
        (false, true) => format!("**{lead}:** {gloss}"),
        (false, false) => format!("{lead}: {gloss}"),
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

    /// A gloss follows the colon; none, or only whitespace, ends the sentence at a full stop
    /// with nothing after it — in both the bold and the plain form (#1897).
    #[test]
    fn a_sentence_with_no_gloss_ends_at_a_full_stop() {
        let lead = "This corpus's practice is `inquiry`";
        assert_eq!(
            practice_sentence(lead, "questions opened", true),
            "**This corpus's practice is `inquiry`:** questions opened."
        );
        assert_eq!(
            practice_sentence(lead, "questions opened", false),
            "This corpus's practice is `inquiry`: questions opened."
        );
        for gloss in ["", "  \n\t "] {
            assert_eq!(
                practice_sentence(lead, gloss, true),
                "**This corpus's practice is `inquiry`.**"
            );
            assert_eq!(
                practice_sentence(lead, gloss, false),
                "This corpus's practice is `inquiry`."
            );
        }
    }

    /// The opening line of the block, for a profile whose gloss line is `gloss_line`.
    fn opening_line(gloss_line: &str) -> String {
        let profile =
            Profile::parse(&format!("kuten: inquiry\nrevision: 3\n{gloss_line}")).unwrap();
        let text = render_block(Some(&declaration(3)), Some(&profile));
        text.lines().next().unwrap().to_string()
    }

    #[test]
    fn a_profile_with_no_gloss_opens_its_block_at_a_full_stop() {
        let want = "**This corpus's practice is `inquiry`, at revision 3.**";
        assert_eq!(opening_line(""), want);
        assert_eq!(opening_line("gloss: \"\"\n"), want);
        assert_eq!(opening_line("gloss: \"   \"\n"), want);
    }

    #[test]
    fn a_profile_with_a_gloss_opens_its_block_at_a_colon() {
        assert_eq!(
            opening_line("gloss: questions opened\n"),
            "**This corpus's practice is `inquiry`, at revision 3:** questions opened."
        );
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

    /// The whole block for the fixture profile, line for line. The wording rows live here: a
    /// changed word in any slot's line is a different block.
    #[test]
    fn the_block_for_the_fixture_profile_reads_exactly_so() {
        let text = render_block(Some(&declaration(1)), Some(&profile()));
        assert_eq!(text, FIXTURE_BLOCK);
    }

    const FIXTURE_BLOCK: &str = concat!(
        "**This corpus's practice is `inquiry`, at revision 1:** questions opened, and settled.\n",
        "\n",
        "- **Phases** \u{2014} Investigation, Extraction. Between 12% and 27% of commits settle one.\n",
        "- **Vocabulary** \u{2014} 2 verbs, and between 0% and 2% of commits outside them.\n",
        "- **Object** \u{2014} the corpus is authored in git, so its history is the record.\n",
        "- **Questions** \u{2014} this practice presses toward epistemic ones. It creates the pressure and authors nothing.\n",
        "- **Contribution** \u{2014} a session's work is read against ",
        "`register` (of the commits whose verb the vocabulary recognizes, how many carry testimony rather than housekeeping), ",
        "`landing` (of the nodes this range added and left standing, how many something points at) and ",
        "`questions` (how many of those nodes are open questions \u{2014} a number, never a threshold). ",
        "`yidam score <range>` reports one row each, with the evidence, and no overall number.\n",
        "\n",
        "It narrows the loop and may not widen the model, and it binds nobody: divergence from it is a question for a person, not a defect. Ask `yidam kuten check`.",
    );

    /// A declaration at one revision over a profile at another: the header quotes the
    /// declaration's, and the note quotes the profile's first and the declaration's second.
    /// The numbers are chosen so no digit of one appears in the other.
    #[test]
    fn the_revision_note_reads_each_number_in_its_place() {
        let profile =
            Profile::parse("kuten: inquiry\nrevision: 58\ngloss: questions opened\n").unwrap();
        let text = render_block(Some(&declaration(37)), Some(&profile));
        assert_eq!(
            text,
            "**This corpus's practice is `inquiry`, at revision 37:** questions opened.\n\
             \n\
             > The vendored profile is at revision 58, and the decision record names 37. \
             Re-vendor, or record a superseding decision.\n\
             \n\
             \n\
             It narrows the loop and may not widen the model, and it binds nobody: divergence \
             from it is a question for a person, not a defect. Ask `yidam kuten check`."
        );
    }

    /// The note exists for a disagreement and for nothing else.
    #[test]
    fn a_declaration_and_profile_at_one_revision_render_no_note() {
        let profile =
            Profile::parse("kuten: inquiry\nrevision: 58\ngloss: questions opened\n").unwrap();
        let text = render_block(Some(&declaration(58)), Some(&profile));
        assert_eq!(
            text,
            "**This corpus's practice is `inquiry`, at revision 58:** questions opened.\n\
             \n\
             \n\
             It narrows the loop and may not widen the model, and it binds nobody: divergence \
             from it is a question for a person, not a defect. Ask `yidam kuten check`."
        );
    }

    /// The count is the number of verbs the profile lists, and 5 appears nowhere else in
    /// the block.
    #[test]
    fn the_vocabulary_line_counts_the_verbs_the_profile_lists() {
        let profile = Profile::parse(
            "kuten: inquiry\nrevision: 3\n\
             vocabulary:\n  verbs: [establish, open, settle, retire, amend]\n  \
             off_vocabulary_share: {low: 0.03, high: 0.08}\n",
        )
        .unwrap();
        let text = render_block(Some(&declaration(3)), Some(&profile));
        assert_eq!(
            text,
            "**This corpus's practice is `inquiry`, at revision 3.**\n\
             \n\
             - **Vocabulary** \u{2014} 5 verbs, and between 3% and 8% of commits outside them.\n\
             \n\
             It narrows the loop and may not widen the model, and it binds nobody: divergence \
             from it is a question for a person, not a defect. Ask `yidam kuten check`."
        );
    }

    #[test]
    fn a_gloss_ending_in_a_stop_other_than_a_full_stop_is_left_alone() {
        assert_eq!(stopped("is it settled?"), "is it settled?");
        assert_eq!(stopped("it is settled!"), "it is settled!");
        assert_eq!(stopped("  it is settled!  "), "it is settled!");
    }

    #[test]
    fn list_reads_as_an_english_list_of_none_one_two_and_three() {
        let items = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(list(&items(&[])), "no criteria at all");
        assert_eq!(list(&items(&["a"])), "a");
        assert_eq!(list(&items(&["a", "b"])), "a and b");
        assert_eq!(list(&items(&["a", "b", "c"])), "a, b and c");
        assert_eq!(list(&items(&["a", "b", "c", "d"])), "a, b, c and d");
    }

    #[test]
    fn a_share_band_reads_as_two_whole_percents_joined_by_and() {
        let band = kuten::Band {
            low: 0.12,
            high: 0.27,
        };
        assert_eq!(share_band(band), "12% and 27%");
    }

    /// A rubric of nothing and a rubric of one render the first two arms of `list` in place.
    #[test]
    fn a_rubric_of_no_criteria_and_of_one_render_whole() {
        let tail = "\nIt narrows the loop and may not widen the model, and it binds nobody: \
                    divergence from it is a question for a person, not a defect. Ask `yidam kuten check`.";
        let none =
            Profile::parse("kuten: inquiry\nrevision: 3\nrubric:\n  criteria: []\n").unwrap();
        assert_eq!(
            render_block(Some(&declaration(3)), Some(&none)),
            format!(
                "**This corpus's practice is `inquiry`, at revision 3.**\n\n\
                 - **Contribution** \u{2014} a session's work is read against no criteria at all. \
                 `yidam score <range>` reports one row each, with the evidence, and no overall number.\n{tail}"
            )
        );
        let one = Profile::parse("kuten: inquiry\nrevision: 3\nrubric:\n  criteria: [sourcing]\n")
            .unwrap();
        assert_eq!(
            render_block(Some(&declaration(3)), Some(&one)),
            format!(
                "**This corpus's practice is `inquiry`, at revision 3.**\n\n\
                 - **Contribution** \u{2014} a session's work is read against `sourcing` \
                 (declared here and not implemented by this binary). \
                 `yidam score <range>` reports one row each, with the evidence, and no overall number.\n{tail}"
            )
        );
    }
}
