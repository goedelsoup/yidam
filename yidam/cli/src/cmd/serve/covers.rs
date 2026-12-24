//! `covers` — whether the corpus has words for a question, before it is asked (#1906).
//!
//! # What it answers, and what it cannot
//!
//! Every content word of the question is looked up in the corpus's own vocabulary: the names
//! it has written down for its classes, properties, relationships and nodes. A word found there
//! is a word the corpus uses; a word found nowhere is the useful output, because it names the
//! term an agent should rephrase or the gap a curator should hear about.
//!
//! **Advisory, and only that.** A pass says the words are present, not that the question is
//! answerable: `hospital` and `count` can both be corpus words while no node counts hospitals.
//! A fail is the stronger statement and still not a proof, since a corpus can discuss a subject
//! in its descriptions without ever naming it. The answer carries the sentence that says so on
//! every call, so a client that drops this doc still reads it.
//!
//! # Why names and not prose
//!
//! Descriptions and bodies are deliberately not read. They hold every word the corpus has ever
//! used in passing, so a vocabulary built from them would pass nearly every question and tell
//! a caller nothing. Names are what an author chose to make addressable; a question whose
//! content words all land there is a question phrased in the corpus's own terms.
//!
//! # Deterministic, and no retrieval
//!
//! No model, no index, no search: the vocabulary is a projection of the startup snapshot, and
//! a word matches exactly or by [`same_word`], the word-form rule `check-diff` already uses to
//! say `sponsorship` and `sponsored` are one root. So `hospitals` finds `hospital`, the same
//! answer on every server, and nothing about this call depends on the build's features.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use super::refusal::{Code, Refusal};
use super::ServerState;
use crate::cmd::check_diff::near::same_word;

/// The words that carry no subject, dropped before the corpus is consulted.
///
/// **Closed and small on purpose.** It is function words, auxiliaries and the question words a
/// plain-language question opens with, and nothing that could be a domain term: `count`,
/// `rate` and `change` stay, because a corpus may well name them. A word wrongly kept here
/// costs a false *unmatched*, which the caller can see and discount; a domain word wrongly
/// listed here would be dropped silently, and a check whose job is to name the missing word
/// would never name it.
pub(crate) const STOPWORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be",
    "been", "before", "being", "between", "both", "but", "by", "can", "could", "did", "do", "does",
    "doing", "done", "during", "each", "either", "for", "from", "had", "has", "have", "having",
    "he", "her", "hers", "him", "his", "how", "i", "if", "in", "into", "is", "it", "its", "many",
    "may", "me", "might", "more", "most", "much", "must", "my", "neither", "no", "nor", "not",
    "of", "on", "or", "our", "ours", "shall", "she", "should", "so", "some", "than", "that", "the",
    "their", "theirs", "them", "then", "there", "these", "they", "this", "those", "to", "under",
    "us", "via", "was", "we", "were", "what", "when", "where", "whether", "which", "while", "who",
    "whom", "whose", "why", "will", "with", "within", "without", "would", "you", "your", "yours",
];

/// The sentence every answer carries, pass or fail.
pub(crate) const ADVISORY: &str = "A pass does not mean the question is answerable.";

/// Where a vocabulary word came from. Serialised by these names, sorted.
const CLASS: &str = "class";
const PROPERTY: &str = "property";
const RELATIONSHIP: &str = "relationship";
const LABEL: &str = "label";
const SLUG: &str = "slug";

/// Every word the corpus names, with the kinds of name it appears in.
type Vocabulary = BTreeMap<String, BTreeSet<&'static str>>;

/// A class file's stem and its contract, or why it did not parse.
type ClassFile = (String, Result<yidam_core::ontology::OntologyClass, String>);

/// The `covers` tool.
pub(crate) fn covers(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    let question = args["question"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("question is required"))?;
    Ok(answer(&vocabulary(state), question))
}

/// This tool's vocabulary over a corpus nobody is serving, for `yidam fit` (#2135).
///
/// Through the server's own loaders, so a word recorded as unmatched is asked again of the
/// same names, and stops being reported once one of them holds it.
pub(crate) struct Names(Vocabulary);

impl Names {
    pub(crate) fn of_corpus(root: &std::path::Path) -> anyhow::Result<Self> {
        let model = crate::model::load_domain_model(root)?;
        let mut nodes = crate::model::corpus_nodes(&model);
        nodes.extend(crate::model::all_dependency_nodes(root)?);
        let classes: Vec<ClassFile> = model
            .classes
            .iter()
            .map(|c| {
                let class = crate::corpus::Class::parse(
                    c.filename.clone(),
                    String::from_utf8_lossy(&c.content).into_owned(),
                );
                (class.name.clone(), class.contract())
            })
            .collect();
        Ok(Self(vocabulary_of(&classes, nodes.iter())))
    }

    /// Whether `covers` would now mark this word matched.
    pub(crate) fn hold(&self, word: &str) -> bool {
        row(&self.0, word).is_none_or(|r| r["matched"] == true)
    }
}

/// A name split into its words: lowercased, on every non-alphanumeric character.
fn words_of(name: &str) -> impl Iterator<Item = String> + '_ {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

fn add(vocab: &mut Vocabulary, name: &str, kind: &'static str) {
    for word in words_of(name) {
        vocab.entry(word).or_default().insert(kind);
    }
}

/// Property names a class declares, nested record fields included: a field is declared by name
/// as surely as its parent is.
fn add_properties(vocab: &mut Vocabulary, props: &[yidam_core::ontology::OntologyProperty]) {
    for prop in props {
        add(vocab, &prop.name, PROPERTY);
        add_properties(vocab, &prop.fields);
    }
}

/// The corpus's vocabulary, from names only — never a description or a body.
///
/// Local and installed nodes alike, because `retrieve` searches both and a question the
/// dependency can answer is a question this server can answer. A node's own `class:` is read
/// as a class name too, so a corpus with no `.ont.yml` still knows the classes it uses.
fn vocabulary(state: &ServerState) -> Vocabulary {
    vocabulary_of(&state.classes, state.nodes.iter().chain(&state.dep_nodes))
}

fn vocabulary_of<'a>(
    classes: &[ClassFile],
    nodes: impl Iterator<Item = &'a super::Node>,
) -> Vocabulary {
    let mut vocab = Vocabulary::new();
    for (stem, contract) in classes {
        add(&mut vocab, stem, CLASS);
        // A class file that does not parse still names a class by its file; what it declares
        // is unreadable, so nothing past the stem is taken from it.
        let Ok(class) = contract else { continue };
        add(&mut vocab, &class.label, CLASS);
        add_properties(&mut vocab, &class.properties);
        for edge in &class.edges {
            add(&mut vocab, &edge.relationship, RELATIONSHIP);
        }
    }
    for node in nodes {
        add(&mut vocab, &node.class, CLASS);
        add(&mut vocab, &node.label, LABEL);
        let slug = node.id.rsplit('/').next().unwrap_or(&node.id);
        add(&mut vocab, slug, SLUG);
        // A relationship written on a link is a name this corpus uses whether or not a class
        // declares it — `query::exec::authored`'s reading, for the same reason.
        for (_, relationship) in &node.links {
            add(&mut vocab, relationship, RELATIONSHIP);
        }
    }
    vocab
}

/// One question word against the vocabulary: the word it matched and that word's kinds.
///
/// Exact first. Otherwise the vocabulary word sharing the longest root under [`same_word`],
/// the first in lexicographic order on a tie, so one corpus always gives one answer.
fn lookup<'v>(vocab: &'v Vocabulary, word: &str) -> Option<(&'v str, &'v BTreeSet<&'static str>)> {
    if let Some((found, kinds)) = vocab.get_key_value(word) {
        return Some((found.as_str(), kinds));
    }
    let mut best: Option<(usize, &str, &BTreeSet<&'static str>)> = None;
    for (candidate, kinds) in vocab {
        let Some(root) = same_word(word, candidate) else {
            continue;
        };
        let len = root.chars().count();
        if best.is_none_or(|(l, _, _)| len > l) {
            best = Some((len, candidate.as_str(), kinds));
        }
    }
    best.map(|(_, found, kinds)| (found, kinds))
}

/// One content word's row, or `None` for a term that is all stopwords.
///
/// A term with inner punctuation (`low-flow`) matches only if each of its parts does, and its
/// `as` is the matched parts rejoined with `-`. A stopword inside such a term is skipped, so
/// `state-of-the-art` asks about `state` and `art`.
fn row(vocab: &Vocabulary, term: &str) -> Option<Value> {
    let parts: Vec<String> = words_of(term)
        .filter(|p| !STOPWORDS.contains(&p.as_str()))
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut kinds: BTreeSet<&str> = BTreeSet::new();
    let mut found: Vec<&str> = Vec::new();
    for part in &parts {
        match lookup(vocab, part) {
            Some((word, of)) => {
                found.push(word);
                kinds.extend(of.iter().copied());
            }
            None => {
                return Some(json!({"word": term, "matched": false, "kinds": [], "as": null}));
            }
        }
    }
    Some(json!({
        "word": term,
        "matched": true,
        "kinds": kinds.into_iter().collect::<Vec<_>>(),
        "as": found.join("-"),
    }))
}

/// The answer for one question against one vocabulary.
fn answer(vocab: &Vocabulary, question: &str) -> Value {
    let mut seen = BTreeSet::new();
    let words: Vec<Value> = crate::retrieval::terms(question)
        .into_iter()
        .filter(|t| !STOPWORDS.contains(&t.as_str()))
        .filter(|t| seen.insert(t.clone()))
        .filter_map(|t| row(vocab, &t))
        .collect();
    let total = words.len();
    let matched = words.iter().filter(|w| w["matched"] == true).count();
    let unmatched = total - matched;
    let absence = (total == 0).then(|| {
        json!({
            "code": "query-no-terms",
            "message": "the question contains no content words once stopwords are dropped, so \
                        nothing was compared against the corpus's vocabulary.",
        })
    });
    json!({
        "words": words,
        "matched": matched,
        "unmatched": unmatched,
        // Null rather than zero with no denominator: *none of no words* is not a share.
        "share": (total > 0).then(|| matched as f64 / total as f64),
        "covered": total > 0 && unmatched == 0,
        "advisory": ADVISORY,
        // No argument this tool takes can be wrong in a way the caller should be told apart
        // from an absence, so it never rejects; the key is present for the shape's sake.
        "rejected": null,
        "absence": absence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::serve::tests::test_state;

    fn ask(question: &str) -> Value {
        covers(&test_state(), &json!({ "question": question })).unwrap()
    }

    fn row_of<'a>(answer: &'a Value, word: &str) -> &'a Value {
        answer["words"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["word"] == word)
            .unwrap_or_else(|| panic!("no row for {word} in {answer}"))
    }

    /// Every content word is a corpus word, so it passes — and says a pass is not an answer.
    #[test]
    fn every_known_word_covers_the_question() {
        let a = ask("Which knowledge graph enables traversal?");
        assert_eq!(a["matched"], 4, "{a}");
        assert_eq!(a["unmatched"], 0, "{a}");
        assert_eq!(a["share"], 1.0, "{a}");
        assert_eq!(a["covered"], true, "{a}");
        assert_eq!(a["advisory"], ADVISORY);
        assert!(a["absence"].is_null() && a["rejected"].is_null(), "{a}");
        let words: Vec<&str> = a["words"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["word"].as_str().unwrap())
            .collect();
        assert_eq!(words, ["knowledge", "graph", "enables", "traversal"]);
        assert_eq!(row_of(&a, "enables")["kinds"], json!(["relationship"]));
        assert_eq!(row_of(&a, "graph")["kinds"], json!(["label", "slug"]));
    }

    /// The unmatched word is the useful output: named, with no kinds and nothing it matched.
    #[test]
    fn an_unknown_word_is_named_and_fails_the_question() {
        let a = ask("How many hydropeaking traversals?");
        assert_eq!(a["covered"], false, "{a}");
        assert_eq!(a["matched"], 1, "{a}");
        assert_eq!(a["unmatched"], 1, "{a}");
        assert_eq!(a["share"], 0.5, "{a}");
        let miss = row_of(&a, "hydropeaking");
        assert_eq!(miss["matched"], false);
        assert_eq!(miss["kinds"], json!([]));
        assert!(miss["as"].is_null());
    }

    /// `traversals` finds `traversal` by the word-form rule, and says which word it found.
    #[test]
    fn a_word_form_matches_and_names_what_it_matched() {
        let a = ask("traversals");
        let r = row_of(&a, "traversals");
        assert_eq!(r["matched"], true, "{a}");
        assert_eq!(r["as"], "traversal");
        assert_eq!(r["kinds"], json!(["label", "slug"]));
    }

    /// Stopwords only: nothing was compared, which is `query-no-terms` and not a fail.
    #[test]
    fn a_question_of_stopwords_compares_nothing() {
        for q in ["which of the most?", "   ", "?!"] {
            let a = ask(q);
            assert_eq!(a["words"], json!([]), "{q}: {a}");
            assert_eq!(a["absence"]["code"], "query-no-terms", "{q}");
            assert!(a["share"].is_null(), "{q}: {a}");
            assert_eq!(a["covered"], false, "{q}");
            assert_eq!(a["matched"], 0);
            assert_eq!(a["unmatched"], 0);
        }
    }

    /// A hyphenated term matches only if each part does.
    #[test]
    fn a_hyphenated_term_needs_every_part() {
        let a = ask("knowledge-graph");
        let r = row_of(&a, "knowledge-graph");
        assert_eq!(r["matched"], true, "{a}");
        assert_eq!(r["as"], "knowledge-graph");

        let a = ask("knowledge-flow");
        assert_eq!(row_of(&a, "knowledge-flow")["matched"], false, "{a}");
        assert_eq!(a["unmatched"], 1);
    }

    /// A relationship written on a link and declared by no class is still a corpus word.
    ///
    /// No fixture corpus under `sdks/parity/mcp/` has a local link of this kind, so the case
    /// lives here rather than in `cases/covers/`.
    #[test]
    fn a_relationship_only_a_link_uses_is_a_corpus_word() {
        let mut state = test_state();
        state.nodes[1]
            .links
            .push(("concept/knowledge-graph".into(), "undergirds".into()));
        let a = covers(&state, &json!({"question": "undergirds"})).unwrap();
        let r = row_of(&a, "undergirds");
        assert_eq!(r["matched"], true, "{a}");
        assert_eq!(r["kinds"], json!(["relationship"]));
    }

    /// A class's file stem and its declared property names count; its description does not.
    #[test]
    fn names_count_and_descriptions_do_not() {
        let mut state = test_state();
        state.classes.push((
            "hospital".to_string(),
            crate::corpus::Class::parse(
                "hospital.ont.yml",
                "class: hospital\nlabel: Care facility\ndescription: Somewhere patients \
                 recover.\nproperties:\n  - name: bed_count\n    type: integer\n",
            )
            .contract(),
        ));
        let a = covers(
            &state,
            &json!({"question": "hospitals care bed count patients"}),
        )
        .unwrap();
        assert_eq!(row_of(&a, "hospitals")["kinds"], json!(["class"]));
        assert_eq!(row_of(&a, "hospitals")["as"], "hospital");
        assert_eq!(row_of(&a, "care")["kinds"], json!(["class"]));
        assert_eq!(row_of(&a, "bed")["kinds"], json!(["property"]));
        assert_eq!(row_of(&a, "count")["kinds"], json!(["property"]));
        assert_eq!(row_of(&a, "patients")["matched"], false, "{a}");
    }

    /// A word the question repeats is one row, in the order it first appeared.
    #[test]
    fn a_repeated_word_is_one_row() {
        let a = ask("graph traversal graph");
        assert_eq!(a["words"].as_array().unwrap().len(), 2, "{a}");
        assert_eq!(a["words"][0]["word"], "graph");
    }

    /// `words` is the answer's only array, so the call record's row count is the word count.
    #[test]
    fn words_is_the_only_top_level_array() {
        let a = ask("graph hydropeaking");
        let arrays = a
            .as_object()
            .unwrap()
            .values()
            .filter(|v| v.is_array())
            .count();
        assert_eq!(arrays, 1, "{a}");
    }

    /// The installed dependency's nodes are vocabulary too, as they are `retrieve`'s corpus.
    #[test]
    fn a_dependency_node_is_vocabulary() {
        let a = ask("upstream");
        assert_eq!(row_of(&a, "upstream")["matched"], true, "{a}");
    }

    #[test]
    fn a_missing_question_is_refused() {
        let err = covers(&test_state(), &json!({})).unwrap_err().to_string();
        assert!(err.contains("question"), "{err}");
    }
}
