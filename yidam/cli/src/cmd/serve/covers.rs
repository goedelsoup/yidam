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
    // Absent is false, as on `query`: a caller that did not ask reads one vocabulary and gets
    // the answer this tool has always given.
    Ok(match args["across"].as_bool().unwrap_or(false) {
        false => answer(&vocabulary(state), question),
        true => answer_across(&corpora(state), question),
    })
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
        let classes: Vec<crate::corpus::Class> = model
            .classes
            .iter()
            .map(|c| {
                crate::corpus::Class::parse(
                    c.filename.clone(),
                    String::from_utf8_lossy(&c.content).into_owned(),
                )
            })
            .collect();
        Ok(Self(vocabulary_of(
            &class_files(&classes),
            &classes,
            nodes.iter(),
        )))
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
///
/// No installed class file is read, so a dependency's class label or declared other name is
/// not here. `across` reads those, each under the corpus it is in.
fn vocabulary(state: &ServerState) -> Vocabulary {
    vocabulary_of(
        &state.classes,
        &state.ontology,
        state.nodes.iter().chain(&state.dep_nodes),
    )
}

/// The one builder, of the plain vocabulary, of each corpus's under `across`, and of `fit`'s.
///
/// `named` are the same class files as `classes`, read for the names each class goes by.
/// [`crate::corpus::Class::names`] is the list the `elsewhere` hint resolves a class against
/// (RFC-0100 §3.2), a declared other name included (#3098). Reading it here is what keeps them
/// from disagreeing: a corpus the hint says names a class is a corpus this names the word in.
///
/// An instance's `aliases:` are not read, on any path.
fn vocabulary_of<'a>(
    classes: &[ClassFile],
    named: &[crate::corpus::Class],
    nodes: impl Iterator<Item = &'a super::Node>,
) -> Vocabulary {
    let mut vocab = Vocabulary::new();
    for class in named {
        for (_, name) in class.names() {
            add(&mut vocab, &name, CLASS);
        }
    }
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

// ── across the dependency set (RFC-0100 §3.1) ────────────────────────────────

/// How the corpus being served is named among the corpora `across` reads.
///
/// `.`, the spelling `intersect` and `gather` already use for this repository beside its
/// dependencies. A dependency cannot take the name: `tonpa.toml` refuses it.
pub(crate) const HOST: &str = ".";

/// One corpus `across` reads: the one being served, or one installed dependency.
struct Held {
    name: String,
    /// Read from a sibling's working tree, with no commit behind what was read. Always false
    /// for the corpus being served.
    unpinned: bool,
    vocab: Vocabulary,
}

/// A corpus's class files as this tool reads them: the stem and the contract.
fn class_files(classes: &[crate::corpus::Class]) -> Vec<ClassFile> {
    classes
        .iter()
        .map(|c| (c.name.clone(), c.contract()))
        .collect()
}

/// One corpus's own vocabulary, by [`vocabulary_of`].
fn held<'a>(
    name: &str,
    unpinned: bool,
    files: &[ClassFile],
    classes: &[crate::corpus::Class],
    nodes: impl Iterator<Item = &'a super::Node>,
) -> Held {
    Held {
        name: name.to_string(),
        unpinned,
        vocab: vocabulary_of(files, classes, nodes),
    }
}

/// The corpus being served, then every installed dependency by name, each on its own.
///
/// **The set `query --across` reads, from the snapshot it reads.** The dependencies are
/// [`ServerState::dependencies`], their nodes are the startup walk and their class files are
/// the spanning graph's, so a word this names in a dependency is a word a spanning query is
/// checked against there. A live path dependency is in that set, read where it sits, and is
/// marked `unpinned` wherever it is named.
///
/// Never merged. Plain `covers` folds the installed nodes into one vocabulary because
/// `retrieve` searches both; here the question is which corpus, so each keeps its own.
fn corpora(state: &ServerState) -> Vec<Held> {
    let mut out = vec![held(
        HOST,
        false,
        &state.classes,
        &state.ontology,
        state.nodes.iter(),
    )];
    for (name, dep) in &state.dependencies {
        let classes: &[crate::corpus::Class] = state
            .graph_across
            .iter()
            .flat_map(|g| g.across.iter())
            .find(|f| &f.package == name)
            .map(|f| f.classes.as_slice())
            .unwrap_or(&[]);
        out.push(held(
            name,
            dep.kind == crate::deps::DependencyKind::Path,
            &class_files(classes),
            classes,
            state
                .dep_nodes
                .iter()
                .filter(|n| n.origin.as_deref() == Some(name.as_str())),
        ));
    }
    out
}

/// The fewest corpora that between them name every matched word.
///
/// `needs[w]` is the corpora, by position, that name matched word `w`. Among the smallest
/// sets, the one that keeps the corpus being served wins, then the earliest by name, so one
/// question has one answer. Exact while the corpora that matched anything are few enough to
/// try every set of; past that, the corpus naming the most uncovered words is taken first.
fn spans(needs: &[BTreeSet<usize>]) -> BTreeSet<usize> {
    const EXACT: usize = 16;
    let candidates: Vec<usize> = needs
        .iter()
        .flatten()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if candidates.len() <= EXACT {
        let mut best: Option<Vec<usize>> = None;
        for mask in 0u32..(1u32 << candidates.len()) {
            let set: Vec<usize> = candidates
                .iter()
                .enumerate()
                .filter(|(bit, _)| mask & (1 << bit) != 0)
                .map(|(_, c)| *c)
                .collect();
            if !needs
                .iter()
                .all(|need| set.iter().any(|c| need.contains(c)))
            {
                continue;
            }
            // Fewest first, then the earliest corpora: the corpus being served is position 0.
            if best
                .as_ref()
                .is_none_or(|b| (set.len(), &set) < (b.len(), b))
            {
                best = Some(set);
            }
        }
        return best.unwrap_or_default().into_iter().collect();
    }
    let mut left: Vec<&BTreeSet<usize>> = needs.iter().collect();
    let mut out = BTreeSet::new();
    while !left.is_empty() {
        let Some(&pick) = candidates.iter().max_by_key(|c| {
            (
                left.iter().filter(|n| n.contains(c)).count(),
                std::cmp::Reverse(**c),
            )
        }) else {
            break;
        };
        out.insert(pick);
        left.retain(|n| !n.contains(&pick));
    }
    out
}

/// The answer for one question against each corpus on its own.
///
/// Every key plain `covers` answers with is here and means the same thing, counted over the
/// corpora together: a word is matched when any one corpus names it. A hyphenated term is
/// matched only where one corpus names every part, because a term whose parts are split
/// between two corpora is a term neither can be asked about. Each row adds `corpora`, the
/// corpora that name the word, and the answer adds `across`: what was read, and `spans`.
fn answer_across(corpora: &[Held], question: &str) -> Value {
    let mut seen = BTreeSet::new();
    let mut needs: Vec<BTreeSet<usize>> = Vec::new();
    let mut named = vec![0usize; corpora.len()];
    let mut words: Vec<Value> = Vec::new();
    for term in crate::retrieval::terms(question)
        .into_iter()
        .filter(|t| !STOPWORDS.contains(&t.as_str()))
        .filter(|t| seen.insert(t.clone()))
    {
        let mut within: Vec<Value> = Vec::new();
        let mut kinds: BTreeSet<String> = BTreeSet::new();
        let mut found: Option<Value> = None;
        let mut need = BTreeSet::new();
        let mut content = false;
        for (at, corpus) in corpora.iter().enumerate() {
            // `None` is a term of stopwords alone, which is one in every corpus.
            let Some(row) = row(&corpus.vocab, &term) else {
                continue;
            };
            content = true;
            if row["matched"] != true {
                continue;
            }
            kinds.extend(
                row["kinds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|k| k.as_str().map(str::to_string)),
            );
            found.get_or_insert_with(|| row["as"].clone());
            need.insert(at);
            named[at] += 1;
            within.push(json!({
                "corpus": corpus.name,
                "unpinned": corpus.unpinned,
                "as": row["as"],
                "kinds": row["kinds"],
            }));
        }
        if !content {
            continue;
        }
        let matched = !within.is_empty();
        if matched {
            needs.push(need);
        }
        words.push(json!({
            "word": term,
            "matched": matched,
            "kinds": kinds.into_iter().collect::<Vec<_>>(),
            "as": found.unwrap_or(Value::Null),
            "corpora": within,
        }));
    }
    let needed = spans(&needs);
    let mut out = summary(words);
    out["across"] = json!({
        "corpora": corpora
            .iter()
            .enumerate()
            .map(|(at, c)| json!({
                "corpus": c.name,
                "unpinned": c.unpinned,
                "matched": named[at],
            }))
            .collect::<Vec<_>>(),
        "spans": needed
            .into_iter()
            .map(|at| corpora[at].name.clone())
            .collect::<Vec<_>>(),
    });
    out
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
    summary(words)
}

/// The counts, the verdict and the fixed keys over a question's rows.
fn summary(words: Vec<Value>) -> Value {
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

    // ── across (RFC-0100 §3.1) ───────────────────────────────────────────────

    fn ask_across(state: &ServerState, question: &str) -> Value {
        covers(state, &json!({ "question": question, "across": true })).unwrap()
    }

    fn in_corpora(answer: &Value, word: &str) -> Vec<String> {
        row_of(answer, word)["corpora"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["corpus"].as_str().unwrap().to_string())
            .collect()
    }

    /// The four places a word can be: here only, in the dependency only, in both, in neither.
    #[test]
    fn across_names_the_corpora_that_matched_each_word() {
        let a = ask_across(&test_state(), "traversal upstream knowledge hydropeaking");
        assert_eq!(in_corpora(&a, "traversal"), [HOST]);
        assert_eq!(in_corpora(&a, "upstream"), ["upstream"]);
        assert_eq!(in_corpora(&a, "knowledge"), [HOST, "upstream"]);
        assert!(in_corpora(&a, "hydropeaking").is_empty());
        assert_eq!(row_of(&a, "hydropeaking")["matched"], false, "{a}");
        assert_eq!((&a["matched"], &a["unmatched"]), (&json!(3), &json!(1)));
        assert_eq!(a["covered"], false);
        assert_eq!(a["across"]["spans"], json!([HOST, "upstream"]), "{a}");
        assert_eq!(
            a["across"]["corpora"],
            json!([
                {"corpus": HOST, "unpinned": false, "matched": 2},
                {"corpus": "upstream", "unpinned": false, "matched": 2},
            ]),
            "{a}"
        );
        assert_eq!(a["advisory"], ADVISORY);
    }

    /// A row says what the word is in each corpus, which need not be the same there.
    #[test]
    fn across_gives_each_corpus_its_own_word_and_kinds() {
        let a = ask_across(&test_state(), "graph");
        assert_eq!(
            row_of(&a, "graph")["corpora"],
            json!([
                {"corpus": HOST, "unpinned": false, "as": "graph", "kinds": ["label", "slug"]},
                {"corpus": "upstream", "unpinned": false, "as": "graph", "kinds": ["label", "slug"]},
            ]),
            "{a}"
        );
    }

    /// A word both corpora name needs one of them, and the corpus being served is the one.
    #[test]
    fn a_word_both_corpora_name_spans_only_this_one() {
        let a = ask_across(&test_state(), "knowledge graph");
        assert_eq!(a["covered"], true, "{a}");
        assert_eq!(a["across"]["spans"], json!([HOST]), "{a}");
    }

    /// Nothing matched, so nothing is needed: `spans` is about the matched words.
    #[test]
    fn a_question_no_corpus_names_spans_nothing() {
        let a = ask_across(&test_state(), "hydropeaking");
        assert_eq!(a["across"]["spans"], json!([]), "{a}");
        assert_eq!(a["across"]["corpora"].as_array().unwrap().len(), 2);
        let none = ask_across(&test_state(), "which of the");
        assert_eq!(none["absence"]["code"], "query-no-terms", "{none}");
        assert_eq!(none["across"]["spans"], json!([]), "{none}");
    }

    /// The fewest corpora, not every corpus that matched something: a dependency that names
    /// all three words is enough alone, though this corpus names two of them.
    #[test]
    fn spans_is_the_fewest_corpora_and_keeps_the_earliest_on_a_tie() {
        let set = |c: &[usize]| c.iter().copied().collect::<BTreeSet<usize>>();
        assert_eq!(
            spans(&[set(&[0, 1]), set(&[0, 1]), set(&[1])]),
            set(&[1]),
            "one corpus names every word"
        );
        assert_eq!(
            spans(&[set(&[0]), set(&[1, 2])]),
            set(&[0, 1]),
            "two are needed, and the earlier of the two that tie is taken"
        );
        assert_eq!(spans(&[set(&[1, 2]), set(&[0, 1, 2])]), set(&[1]));
        assert!(spans(&[]).is_empty());
        // Past the size every set is tried at, one corpus per word is still one per word.
        let many: Vec<BTreeSet<usize>> = (0..20).map(|c| set(&[c])).collect();
        assert_eq!(spans(&many).len(), 20);
    }

    /// A term's parts split between two corpora is a term neither can be asked about.
    #[test]
    fn a_hyphenated_term_is_matched_only_where_one_corpus_names_every_part() {
        let a = ask_across(&test_state(), "traversal-upstream knowledge-graph");
        assert_eq!(row_of(&a, "traversal-upstream")["matched"], false, "{a}");
        assert_eq!(in_corpora(&a, "knowledge-graph"), [HOST, "upstream"]);
    }

    /// No dependency installed is an answer for this corpus, and it lists what was read.
    #[test]
    fn across_with_nothing_installed_answers_for_this_corpus_alone() {
        let mut state = test_state();
        state.dependencies.clear();
        state.dep_nodes.clear();
        let a = ask_across(&state, "traversal upstream");
        assert_eq!(
            a["across"]["corpora"],
            json!([{"corpus": HOST, "unpinned": false, "matched": 1}]),
            "{a}"
        );
        assert_eq!(in_corpora(&a, "traversal"), [HOST]);
        assert_eq!(row_of(&a, "upstream")["matched"], false, "{a}");
        assert_eq!(a["across"]["spans"], json!([HOST]));
    }

    /// A live path dependency is read, and says so wherever it is named.
    #[test]
    fn a_live_path_dependency_is_marked_unpinned_on_every_row() {
        let mut state = test_state();
        state.dependencies.get_mut("upstream").unwrap().kind = crate::deps::DependencyKind::Path;
        let a = ask_across(&state, "upstream");
        assert_eq!(
            row_of(&a, "upstream")["corpora"][0]["unpinned"],
            true,
            "{a}"
        );
        assert_eq!(a["across"]["corpora"][1]["unpinned"], true, "{a}");
        assert_eq!(a["across"]["corpora"][0]["unpinned"], false, "{a}");
    }

    /// A dependency's class files are its vocabulary, and so is a name its class declares as
    /// another name: the list [`crate::corpus::classes_named`] resolves the hint against.
    #[test]
    fn a_dependency_names_a_word_by_a_class_file_and_by_a_declared_other_name() {
        let mut state = test_state();
        let classes = vec![crate::corpus::Class::parse(
            "corpus/memo.ont.yml",
            "class: memo\nlabel: Minute\naliases:\n  - note\nproperties:\n  - name: \
             author\n    type: string\n",
        )];
        // What the hint asks, of the same class file.
        assert_eq!(
            crate::corpus::classes_named(&classes, "note")[0].1,
            crate::corpus::NamedBy::Alias
        );
        state.graph_across = Some(crate::cmd::query::Graph {
            across: vec![crate::cmd::query::Foreign {
                package: "upstream".into(),
                nodes: Vec::new(),
                edges: crate::corpus::Edges::build(&[]),
                classes,
                universal: crate::universal::Universal::parse(""),
                corpus_dir: "corpus".into(),
            }],
            ..crate::cmd::query::Graph::load(std::path::Path::new("/nonexistent/query-fixture"))
        });
        let a = ask_across(&state, "note memo minute author");
        for word in ["note", "memo", "minute"] {
            assert_eq!(in_corpora(&a, word), ["upstream"], "{word}: {a}");
            assert_eq!(row_of(&a, word)["kinds"], json!(["class"]), "{word}");
        }
        assert_eq!(row_of(&a, "author")["kinds"], json!(["property"]), "{a}");
        // A plain call reads no dependency's class file, as before.
        let plain = covers(&state, &json!({"question": "memo author"})).unwrap();
        assert_eq!(plain["matched"], 0, "{plain}");
    }

    /// The corpus's own class goes by a declared other name with the flag and without it
    /// (#3098). An alias the lint reports names nothing, and an instance's is not read.
    #[test]
    fn a_class_of_this_corpus_is_named_by_a_declared_other_name() {
        let mut state = test_state();
        let class = crate::corpus::Class::parse(
            "corpus/organization.ont.yml",
            "class: organization\nlabel: Body\naliases:\n  - company\n  - 7\n",
        );
        state.classes = class_files(std::slice::from_ref(&class));
        state.ontology = vec![class];
        let question = "organization body company 7";
        let plain = covers(&state, &json!({ "question": question })).unwrap();
        let across = ask_across(&state, question);
        for a in [&plain, &across] {
            for word in ["organization", "body", "company"] {
                assert_eq!(row_of(a, word)["matched"], true, "{word}: {a}");
                assert_eq!(row_of(a, word)["kinds"], json!(["class"]), "{word}");
            }
            assert_eq!(row_of(a, "7")["matched"], false, "{a}");
        }
        assert_eq!(in_corpora(&across, "company"), [HOST]);
    }

    /// A call that does not pass `across`, or passes false, is the call it always was: the
    /// same keys and the same values, with no row naming a corpus.
    #[test]
    fn without_across_the_answer_is_the_one_it_was() {
        let state = test_state();
        let question = "Which knowledge graph enables hydropeaking upstream?";
        let plain = covers(&state, &json!({ "question": question })).unwrap();
        assert_eq!(
            plain,
            json!({
                "words": [
                    {"word": "knowledge", "matched": true, "kinds": ["label", "slug"], "as": "knowledge"},
                    {"word": "graph", "matched": true, "kinds": ["label", "slug"], "as": "graph"},
                    {"word": "enables", "matched": true, "kinds": ["relationship"], "as": "enables"},
                    {"word": "hydropeaking", "matched": false, "kinds": [], "as": null},
                    {"word": "upstream", "matched": true, "kinds": ["label", "slug"], "as": "upstream"},
                ],
                "matched": 4,
                "unmatched": 1,
                "share": 0.8,
                "covered": false,
                "advisory": ADVISORY,
                "rejected": null,
                "absence": null,
            })
        );
        let off = covers(&state, &json!({ "question": question, "across": false })).unwrap();
        assert_eq!(off, plain);
    }

    #[test]
    fn a_missing_question_is_refused() {
        let err = covers(&test_state(), &json!({})).unwrap_err().to_string();
        assert!(err.contains("question"), "{err}");
    }
}
