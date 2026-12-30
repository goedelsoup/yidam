//! What a run of record lines adds up to, in a shape that adds up again.
//!
//! The report and the fold (#1018) read the same lines and must agree on what they say, so
//! both go through this one type: `yidam record` tallies the file, `--fold` tallies it and
//! commits the tally, and a later `yidam record` merges the committed tally with whatever the
//! file has gained since. Every field is therefore one that **merges exactly** — a sum, a set,
//! a min or a max, a histogram — and nothing is kept that a merge would have to approximate.
//! That is why latency is a histogram of milliseconds rather than a median: a median of two
//! medians is not the median, and a report that changed its p50 because a fold happened would
//! be reporting the fold rather than the calls.
//!
//! # What it keeps from a line, and what it does not
//!
//! Every count the report draws, and the set of nodes `retrieve` returned with how often. Not
//! the lines. The per-call `node_ids` set is what makes two calls look related (the module
//! doc in `serve/record.rs` states that cost); once tallied, an id has a count and no
//! neighbours, so the history carries *how often this node came back* and nothing that groups
//! one caller's answers together. A question is named only for the calls that came back empty,
//! because *how many distinct questions came back empty* is a set and cannot be summed. For
//! those calls and for refused ones, [`Gap`] also keeps the reason's code, the declared name it
//! is about, and how often and when each question was asked (#2135). A question enters by its
//! `args_digest`, and [`Tally::key`] replaces that before a fold commits it (#2552). A line's `words`
//! are the caller's text. They are parsed for the report on this machine and tallied by
//! nothing, so the committed file cannot hold one.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::key::{is_keyed, Key};

/// One line, read as far as it can be.
#[derive(Debug, Default)]
pub(crate) struct Line {
    pub at: Option<u64>,
    pub commit: Option<String>,
    pub tool: String,
    pub digest: Option<String>,
    pub error: bool,
    pub results: Option<u64>,
    pub degraded: Option<bool>,
    pub rejected: Option<bool>,
    pub ms: Option<u64>,
    pub node_ids: Option<Vec<String>>,
    /// Whether the line carries a `reason` key at all. A writer older than #2135 has none.
    pub reasoned: bool,
    pub reason: Option<String>,
    pub class: Option<String>,
    pub relationship: Option<String>,
    /// How many words `covers` could not place.
    pub unmatched: Option<u64>,
    /// Those words, or an undeclared name. `None` where the corpus does not keep them.
    /// Nothing here tallies them, so a fold cannot commit them.
    pub words: Option<Vec<String>>,
}

/// A line as a [`Line`], or `None` for one that is not an object naming a tool.
pub(crate) fn parse(text: &str) -> Option<Line> {
    let v: Value = serde_json::from_str(text).ok()?;
    let o = v.as_object()?;
    let str_of = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_string);
    let list_of = |k: &str| {
        o.get(k).and_then(Value::as_array).map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
    };
    Some(Line {
        at: o.get("at").and_then(Value::as_u64),
        commit: str_of("commit"),
        tool: str_of("tool")?,
        digest: str_of("args_digest"),
        error: o.get("outcome").and_then(Value::as_str) == Some("error"),
        results: o.get("results").and_then(Value::as_u64),
        degraded: o.get("degraded").and_then(Value::as_bool),
        rejected: o.get("rejected").and_then(Value::as_bool),
        ms: o.get("ms").and_then(Value::as_u64),
        node_ids: list_of("node_ids"),
        reasoned: o.contains_key("reason"),
        reason: str_of("reason"),
        class: str_of("class"),
        relationship: str_of("relationship"),
        unmatched: o.get("unmatched").and_then(Value::as_u64),
        words: list_of("words"),
    })
}

impl Line {
    /// An answer with no rows that was not a rejection — the record's reason to exist.
    ///
    /// `rejected` absent reads as not rejected: a writer too old to report it answered, and
    /// what it answered with was zero rows.
    pub fn empty(&self) -> bool {
        !self.error && self.results == Some(0) && self.rejected != Some(true)
    }
}

/// Every count the report draws, over some run of lines.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Tally {
    /// Lines read as calls.
    pub calls: usize,
    /// Lines that were not a JSON object naming a `tool`.
    pub unreadable: usize,
    /// Every corpus commit a call answered from.
    pub commits: BTreeSet<String>,
    pub first_at: Option<u64>,
    pub last_at: Option<u64>,
    pub empty: usize,
    /// Every question that came back empty: its `args_digest`, or that [keyed](Tally::key).
    pub empty_questions: BTreeSet<String>,
    pub errors: usize,
    pub tools: BTreeMap<String, ToolTally>,
    pub retrieved: Retrieved,
    /// Calls whose line could say why the answer held nothing. The rest are an older writer's,
    /// and `calls - reasoned` counts them in an older fold as well.
    pub reasoned: usize,
    /// Every answer that held nothing, by why and by which question (#2135). Sorted by
    /// [`Gap::key`], one entry per key.
    pub gaps: Vec<Gap>,
}

/// The questions one reason answered: a tool, a code, and the declared name it is about.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Gap {
    pub tool: String,
    /// Null where the answer was empty and gave no reason, or the line is an older writer's.
    pub code: Option<String>,
    pub class: Option<String>,
    pub relationship: Option<String>,
    /// The call was refused, so the code is about the call and not a quiet corpus.
    pub rejected: bool,
    /// By `args_digest`, or that [keyed](Tally::key).
    pub questions: BTreeMap<String, Asked>,
}

/// One question's calls: how many, and the first and last of them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Asked {
    pub calls: usize,
    pub first_at: Option<u64>,
    pub last_at: Option<u64>,
}

impl Asked {
    pub fn once(at: Option<u64>) -> Self {
        Self {
            calls: 1,
            first_at: at,
            last_at: at,
        }
    }

    pub fn merge(&mut self, other: &Self) {
        self.calls += other.calls;
        self.first_at = min_of(self.first_at, other.first_at);
        self.last_at = max_of(self.last_at, other.last_at);
    }
}

impl Gap {
    fn key(&self) -> (&str, Option<&str>, Option<&str>, Option<&str>, bool) {
        (
            &self.tool,
            self.code.as_deref(),
            self.class.as_deref(),
            self.relationship.as_deref(),
            self.rejected,
        )
    }
}

/// One tool's share.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ToolTally {
    pub calls: usize,
    pub errors: usize,
    pub empty: usize,
    /// Calls that reported `degraded: true`.
    pub degraded: usize,
    /// Calls that reported `degraded` at all.
    pub reported_degraded: usize,
    /// How many calls took each number of milliseconds.
    pub ms: BTreeMap<u64, usize>,
}

/// What answered `retrieve` calls returned, for the complement #1020 makes computable.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Retrieved {
    /// How many times each id came back.
    pub nodes: BTreeMap<String, usize>,
    /// Answered calls whose line named its nodes.
    pub named: usize,
    /// Answered calls whose line did not — an older writer's.
    pub unnamed: usize,
}

impl Tally {
    /// The tally of a text, one line per call. A line that does not parse is counted, never
    /// dropped: a torn last line from a killed server is the likeliest one.
    pub fn of_text(text: &str) -> Self {
        let mut t = Self::default();
        for raw in text.lines().filter(|l| !l.trim().is_empty()) {
            match parse(raw) {
                Some(line) => t.add(&line),
                None => t.unreadable += 1,
            }
        }
        t
    }

    pub fn add(&mut self, line: &Line) {
        self.calls += 1;
        if let Some(c) = &line.commit {
            self.commits.insert(c.clone());
        }
        if let Some(at) = line.at {
            self.first_at = Some(self.first_at.map_or(at, |f| f.min(at)));
            self.last_at = Some(self.last_at.map_or(at, |l| l.max(at)));
        }
        if line.empty() {
            self.empty += 1;
            if let Some(d) = &line.digest {
                self.empty_questions.insert(d.clone());
            }
        }
        if line.error {
            self.errors += 1;
        }

        let tool = self.tools.entry(line.tool.clone()).or_default();
        tool.calls += 1;
        tool.errors += usize::from(line.error);
        tool.empty += usize::from(line.empty());
        if let Some(d) = line.degraded {
            tool.reported_degraded += 1;
            tool.degraded += usize::from(d);
        }
        if let Some(ms) = line.ms {
            *tool.ms.entry(ms).or_default() += 1;
        }

        self.reasoned += usize::from(line.reasoned);
        // A code marks an answer that held nothing even where `results` could not count it:
        // `query` answers with several arrays, so its empty answers record null rows.
        if !line.error && (line.reason.is_some() || line.empty()) {
            if let Some(d) = &line.digest {
                self.add_gap(&Gap {
                    tool: line.tool.clone(),
                    code: line.reason.clone(),
                    class: line.class.clone(),
                    relationship: line.relationship.clone(),
                    rejected: line.rejected == Some(true),
                    questions: BTreeMap::from([(d.clone(), Asked::once(line.at))]),
                });
            }
        }

        // Only answered calls, from any writer: a refusal returned nothing to name.
        if line.tool == "retrieve" && !line.error {
            match &line.node_ids {
                Some(ids) => {
                    self.retrieved.named += 1;
                    for id in ids {
                        *self.retrieved.nodes.entry(id.clone()).or_default() += 1;
                    }
                }
                None => self.retrieved.unnamed += 1,
            }
        }
    }

    fn add_gap(&mut self, gap: &Gap) {
        match self.gaps.binary_search_by(|g| g.key().cmp(&gap.key())) {
            Ok(i) => {
                for (digest, asked) in &gap.questions {
                    self.gaps[i]
                        .questions
                        .entry(digest.clone())
                        .or_default()
                        .merge(asked);
                }
            }
            Err(i) => self.gaps.insert(i, gap.clone()),
        }
    }

    /// Name every question by its keyed id instead of its plain digest (#2552).
    ///
    /// Ids already keyed stay. Where one question is here both ways, its calls are added
    /// together: a line is tallied once, so the two entries counted different calls.
    pub fn key(&mut self, key: &Key) {
        self.empty_questions = self.empty_questions.iter().map(|d| key.id(d)).collect();
        for gap in &mut self.gaps {
            let mut keyed: BTreeMap<String, Asked> = BTreeMap::new();
            for (digest, asked) in &gap.questions {
                keyed.entry(key.id(digest)).or_default().merge(asked);
            }
            gap.questions = keyed;
        }
    }

    /// Whether any question is still named by a plain digest.
    pub fn holds_plain(&self) -> bool {
        self.gaps
            .iter()
            .flat_map(|g| g.questions.keys())
            .chain(&self.empty_questions)
            .any(|d| !is_keyed(d))
    }

    /// Fold `other` into this, as if its lines had followed these.
    pub fn merge(&mut self, other: &Self) {
        self.calls += other.calls;
        self.unreadable += other.unreadable;
        self.commits.extend(other.commits.iter().cloned());
        self.first_at = min_of(self.first_at, other.first_at);
        self.last_at = max_of(self.last_at, other.last_at);
        self.empty += other.empty;
        self.empty_questions
            .extend(other.empty_questions.iter().cloned());
        self.errors += other.errors;
        for (name, theirs) in &other.tools {
            let ours = self.tools.entry(name.clone()).or_default();
            ours.calls += theirs.calls;
            ours.errors += theirs.errors;
            ours.empty += theirs.empty;
            ours.degraded += theirs.degraded;
            ours.reported_degraded += theirs.reported_degraded;
            for (ms, n) in &theirs.ms {
                *ours.ms.entry(*ms).or_default() += n;
            }
        }
        for (id, n) in &other.retrieved.nodes {
            *self.retrieved.nodes.entry(id.clone()).or_default() += n;
        }
        self.retrieved.named += other.retrieved.named;
        self.retrieved.unnamed += other.retrieved.unnamed;
        self.reasoned += other.reasoned;
        for gap in &other.gaps {
            self.add_gap(gap);
        }
    }
}

impl ToolTally {
    /// The median latency, lower middle on an even count — what sorting every call's `ms`
    /// and taking index `(n - 1) / 2` gives, read off the histogram instead.
    pub fn p50(&self) -> Option<u64> {
        let n: usize = self.ms.values().sum();
        if n == 0 {
            return None;
        }
        let target = (n - 1) / 2;
        let mut seen = 0;
        for (ms, count) in &self.ms {
            seen += count;
            if seen > target {
                return Some(*ms);
            }
        }
        None
    }
}

fn min_of(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn max_of(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(tool: &str, ms: u64, extra: &str) -> String {
        format!(
            r#"{{"at":{at},"commit":"c{ms}","tool":"{tool}","args_digest":"sha256:{ms}","outcome":"ok","results":1,"degraded":true,"rejected":null,"ms":{ms}{extra}}}"#,
            at = 1_758_758_400 + ms,
        )
    }

    /// The property the fold rests on: tallying two halves and merging them says exactly what
    /// tallying the whole does. A field that broke this would make a report change because a
    /// fold happened.
    #[test]
    fn a_merge_of_two_halves_is_the_tally_of_the_whole() {
        let lines = [
            line("retrieve", 3, r#","node_ids":["concept/a","concept/b"]"#),
            line("retrieve", 1, r#","node_ids":["concept/a"]"#),
            line("get_node", 4, ""),
            r#"{"torn"#.to_string(),
            line("retrieve", 2, "").replace(r#""results":1"#, r#""results":0"#),
            line("retrieve", 9, "").replace(r#""outcome":"ok""#, r#""outcome":"error""#),
        ];
        let whole = Tally::of_text(&lines.join("\n"));
        for cut in 0..=lines.len() {
            let mut merged = Tally::of_text(&lines[..cut].join("\n"));
            merged.merge(&Tally::of_text(&lines[cut..].join("\n")));
            assert_eq!(merged, whole, "cut at {cut}");
        }
        assert_eq!(whole.calls, 5);
        assert_eq!(whole.unreadable, 1);
        assert_eq!(whole.retrieved.nodes["concept/a"], 2);
        assert_eq!((whole.retrieved.named, whole.retrieved.unnamed), (2, 1));
    }

    /// A line states no version, so what a later yidam adds to one shows only as a key (#3283).
    #[test]
    fn a_key_a_later_yidam_added_to_a_line_is_read_past() {
        let now = line("retrieve", 3, "");
        let later = line("retrieve", 3, r#","session":{"id":4}"#);
        assert_eq!(Tally::of_text(&later), Tally::of_text(&now));
        assert_eq!(Tally::of_text(&later).calls, 1);
    }

    /// One question an older fold committed plain and a later one keyed is one question, with the
    /// calls of both.
    #[test]
    fn keying_joins_a_question_named_both_ways() {
        let key = Key::fixed(7);
        let asked = |at, digest: &str| {
            line("query", at, r#","reason":"no-match""#)
                .replace(&format!("sha256:{at}"), digest)
                .replace(r#""results":1"#, r#""results":0"#)
        };
        let plain = "sha256:a";
        let mut both = Tally::of_text(&asked(1, plain));
        both.merge(&Tally::of_text(&asked(9, &key.id(plain))));
        assert_eq!(both.empty_questions.len(), 2);
        assert!(both.holds_plain());

        both.key(&key);
        assert!(!both.holds_plain());
        assert_eq!(both.empty_questions, [key.id(plain)].into());
        let asked = &both.gaps[0].questions;
        assert_eq!(asked.len(), 1, "{asked:#?}");
        assert_eq!(asked[&key.id(plain)].calls, 2);

        let once = both.clone();
        both.key(&Key::fixed(8));
        assert_eq!(both, once, "another tree's secret keyed them again");
    }

    /// The same property for the reasons (#2135), over one question asked for two reasons and
    /// two questions asked for one. The words of a line reach no tally, so they reach no fold.
    #[test]
    fn a_merge_keeps_every_gap_and_no_word() {
        let gap = |ms, digest: &str, reason: &str| {
            line(
                "query",
                ms,
                &format!(
                    r#","reason":"{reason}","class":"gage","relationship":null,"words":["hospital"]"#
                ),
            )
            .replace(&format!("sha256:{ms}"), &format!("sha256:{digest}"))
        };
        let lines = [
            gap(5, "a", "class-unpopulated"),
            gap(1, "b", "class-unpopulated"),
            gap(9, "a", "class-unpopulated"),
            gap(2, "a", "no-match"),
            line("list_nodes", 3, r#","reason":null"#),
            line("list_nodes", 4, ""),
        ];
        let whole = Tally::of_text(&lines.join("\n"));
        for cut in 0..=lines.len() {
            let mut merged = Tally::of_text(&lines[..cut].join("\n"));
            merged.merge(&Tally::of_text(&lines[cut..].join("\n")));
            assert_eq!(merged, whole, "cut at {cut}");
        }
        assert_eq!((whole.calls, whole.reasoned), (6, 5));
        assert_eq!(whole.gaps.len(), 2, "{:#?}", whole.gaps);
        let asked = whole.gaps[0].questions["sha256:a"];
        assert_eq!(asked.calls, 2);
        assert_eq!(
            (asked.first_at, asked.last_at),
            (Some(1_758_758_405), Some(1_758_758_409))
        );
        let json = serde_json::to_string(&whole).unwrap();
        assert!(!json.contains("hospital"), "{json}");
        assert_eq!(serde_json::from_str::<Tally>(&json).unwrap(), whole);
    }

    /// The histogram's median is the sorted list's, lower middle on an even count.
    #[test]
    fn a_histogram_median_is_the_lower_middle() {
        let t = |ms: &[u64]| ToolTally {
            ms: ms.iter().fold(BTreeMap::new(), |mut m, ms| {
                *m.entry(*ms).or_default() += 1;
                m
            }),
            ..ToolTally::default()
        };
        assert_eq!(t(&[3, 1, 4, 2]).p50(), Some(2));
        assert_eq!(t(&[5, 5, 1]).p50(), Some(5));
        assert_eq!(t(&[7]).p50(), Some(7));
        assert_eq!(t(&[]).p50(), None);
    }

    /// What reaches the history: counts, and no per-call grouping of ids.
    #[test]
    fn a_tally_keeps_no_line() {
        let t = Tally::of_text(&line("retrieve", 3, r#","node_ids":["concept/a"]"#));
        let json = serde_json::to_string(&t).unwrap();
        assert!(
            !json.contains("sha256:3"),
            "a non-empty call's digest: {json}"
        );
        assert!(json.contains(r#""concept/a":1"#), "{json}");
    }
}
