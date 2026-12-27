//! `yidam retrieve` — the retrieval an agent gets, in a terminal.
//!
//! # Why this exists as a command
//!
//! `retrieve` is the tool an agent reaches for before it knows enough to write a query, and
//! until now the only way to reach it was to be an MCP client. Every other reading surface has
//! a terminal route — `query`, `pack`, `estimate`, `neighbors`, `graph` — and this one did
//! not, which made the one retrieval surface a person could not try the one they were being
//! asked to trust. #835 is what made the gap worth closing rather than noting: a query that
//! can span several corpora needs somebody to be able to *ask* it, and the corpora it spans
//! are named in a config file a person edits.
//!
//! # It is the same path, not a second implementation
//!
//! Dispatched through [`crate::cmd::serve::tools::call`] by tool name, for the reason
//! `bench`'s flat arm gives: this must provably be the retrieval `serve --mcp` performs, not a
//! reimplementation that could quietly differ. So `--format json` emits the MCP contract's own
//! response shape inside the report envelope — one shape for one answer, rather than a second
//! rendering of it that a consumer would have to know which it was reading.

use anyhow::Result;

use crate::report::Format;

/// What a caller asked for.
pub struct Options {
    pub k: usize,
    pub class: Option<String>,
    /// Other corpora sharing the vector index, by a name `[index.remote.corpora]` declares or
    /// by a genesis hash. Empty is this corpus alone.
    pub corpora: Vec<String>,
    /// A predicate over declared date and number properties, in `query`'s filter grammar
    /// (#1029): `began<=1893,ended>?1893`. Typechecked and rejected as `query` would.
    pub r#where: Option<String>,
    /// `snippet` cuts each hit's text to a window around the query; `passage` returns the
    /// whole passage that scored (#2441).
    pub text: String,
    pub format: Format,
}

pub fn retrieve(root: Option<&std::path::Path>, query: &str, opts: Options) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let mut state = crate::cmd::serve::ServerState::load(&root)?;

    let args = serde_json::json!({
        "query": query,
        "k": opts.k,
        "class": opts.class,
        "corpora": opts.corpora,
        "where": opts.r#where,
        "text": opts.text,
    });
    let envelope = crate::cmd::serve::tools::call(&mut state, "retrieve", &args);
    // A tool error is a failure of the call rather than an answer — the same distinction the
    // contract draws for `isError` — so it leaves as an error rather than as a report saying
    // nothing was found.
    if envelope["isError"].as_bool().unwrap_or(false) {
        anyhow::bail!(
            "{}",
            envelope["content"][0]["text"]
                .as_str()
                .unwrap_or("retrieve failed")
        );
    }
    let mut payload: serde_json::Value = envelope["content"][0]["text"]
        .as_str()
        .and_then(|t| serde_json::from_str(t).ok())
        .ok_or_else(|| anyhow::anyhow!("the retrieve envelope carried no JSON payload"))?;

    // **A stale index is said, on every channel the answer leaves by (#2063).** `degraded`
    // reports an index that cannot be used; it never reported one that is merely behind the
    // corpus, and a behind index answers from a mixed state — ranked partly on the live files
    // and shown as the passages indexed before the edit. `doctor` and `index-status` already
    // measure it; the command that serves the results did not. Set on the CLI's report and not
    // on the MCP tool's payload, so the contract is untouched: `null` where no index answered.
    let status = served_index_status(&root, &payload);
    let stale = status.as_ref().map(|s| s.stale_nodes);
    payload["stale_nodes"] = serde_json::json!(stale);
    if let Some(n) = stale.filter(|n| *n > 0) {
        crate::stderr::log_line!("{}", stale_notice(n));
    }
    // A dependency's rows are said stale only where one was shown (#2349): the notice is about
    // the passages in front of the reader, and a dependency nothing matched has none there.
    let shown = status
        .as_ref()
        .map(|s| stale_dependencies_shown(&s.stale_dependencies, &payload));
    payload["stale_dependencies"] = serde_json::json!(shown);
    for name in shown.iter().flatten() {
        crate::stderr::log_line!("{}", stale_dependency_notice(name));
    }

    // **Emitted, then failed.** A rejection is an answer and not a crash, so it is rendered
    // in whichever format was asked for — `cmd::query` states the rule in as many words: a
    // rejection propagated as an ordinary `Err` would print `Error: …` on stderr with an
    // empty stdout, which a `--format json` consumer cannot tell from a truncated pipe. It
    // still exits nonzero — as `report::GateFailed`, which prints nothing above the report
    // — because at a shell a misspelled `--class` or `--corpora` should fail a script;
    // the MCP tool must *not* set `isError` for the same state, and that asymmetry is the
    // contract's (`rejected` is an answer to a client) meeting the shell's (a wrong argument
    // is an error to a caller).
    let rejected = payload["rejected"].is_object();
    crate::report::gate(&root, opts.format, payload, !rejected, |p| {
        print!(
            "{}",
            render(query, opts.r#where.as_deref(), p, &state.corpus_aliases)
        )
    })
}

/// How many corpus files have changed since the index that answered was built — `None` when no
/// index answered (a keyword answer, a rejection), because a count of zero would claim a
/// freshness nothing measured.
fn served_index_status(
    root: &std::path::Path,
    payload: &serde_json::Value,
) -> Option<crate::cmd::status::IndexStatusReport> {
    if payload["degraded"] != serde_json::Value::Bool(false) || payload["rejected"].is_object() {
        return None;
    }
    let status = crate::cmd::status::index_status_data(root);
    status.meta_present.then_some(status)
}

/// The stale dependencies, by name, that a returned row belongs to.
fn stale_dependencies_shown(
    stale: &[crate::cmd::status::StaleDependency],
    payload: &serde_json::Value,
) -> Vec<String> {
    let origins: std::collections::BTreeSet<&str> = payload["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["origin"].as_str())
        .collect();
    stale
        .iter()
        .filter(|d| origins.contains(d.name.as_str()))
        .map(|d| d.name.clone())
        .collect()
}

fn stale_notice(n: usize) -> String {
    format!(
        "index is stale: {n} corpus file(s) changed since it was built, so passage text may \
         differ from the node; run `yidam index build`"
    )
}

fn stale_dependency_notice(name: &str) -> String {
    format!(
        "index is stale for {name}: its rows were not built from the installed copy, so \
         passage text may differ from the node; run `yidam embed && yidam index build`"
    )
}

/// The human rendering.
///
/// Pure, and taking the payload rather than producing it, so what a person sees can be held
/// against a fixture without a corpus, an index or a network — which is the only way the
/// foreign-row case is testable at all.
fn render(
    query: &str,
    r#where: Option<&str>,
    payload: &serde_json::Value,
    aliases: &crate::s3vectors::Aliases,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();

    let scope = payload["scope"].as_str().unwrap_or("local");
    // The predicate beside the query, because a reader of `3 results` needs to know it was
    // three *of the open tenures* and not three of everything (#1029).
    match r#where {
        Some(w) => {
            let _ = writeln!(out, "retrieve {query:?} where [{w}] — scope {scope}");
        }
        None => {
            let _ = writeln!(out, "retrieve {query:?} — scope {scope}");
        }
    }

    if let Some(reason) = payload["degraded_reason"].as_str() {
        let _ = writeln!(out, "  degraded: {reason}");
    }
    if let Some(n) = payload["stale_nodes"].as_u64().filter(|n| *n > 0) {
        let _ = writeln!(out, "  {}", stale_notice(n as usize));
    }
    for name in payload["stale_dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str())
    {
        let _ = writeln!(out, "  {}", stale_dependency_notice(name));
    }
    if let Some(rejected) = payload["rejected"].as_object() {
        let _ = writeln!(
            out,
            "  rejected: {} — {}",
            rejected["code"].as_str().unwrap_or(""),
            rejected["message"].as_str().unwrap_or("")
        );
        return out;
    }
    // The class the filter reached through one of its aliases (RFC-0076 §5), so a reader who
    // typed `company` is not left wondering why every row says `organization`.
    if let (Some(from), Some(class)) = (
        payload["class_resolved_from"].as_str(),
        payload["results"][0]["class"].as_str(),
    ) {
        let _ = writeln!(out, "  class: {from:?} is an alias of `{class}`");
    }

    for row in payload["results"].as_array().into_iter().flatten() {
        let score = row["score"].as_f64().unwrap_or_default();
        // The id where there is one, the path where there is not. A row that resolves to no
        // node still has to be nameable — a catalog source is the ordinary case — and the
        // path is what the index recorded.
        let name = row["id"]
            .as_str()
            .or_else(|| row["path"].as_str())
            .unwrap_or("");
        let label = row["label"].as_str().unwrap_or("");
        // Whose corpus, in the nickname this repository declared for it where it declared
        // one. The identifier above carries the hash regardless — a name is for the person
        // reading and the hash is the identity — see `Aliases::name_of`.
        let whose = match row["corpus"].as_str() {
            Some(id) => match aliases.name_of(id) {
                Some(name) => format!("[{name}] "),
                None => format!("[{id}] "),
            },
            None => String::new(),
        };
        let cut = match row["truncated"].as_bool() {
            Some(true) => "  (text cut to fit the index's per-row ceiling)",
            _ => "",
        };
        // The other name the whole query is, when it is one (RFC-0076 §5): why a row whose
        // label does not read like the query was found.
        let named = match row["matched_alias"]["name"].as_str() {
            Some(alias) => format!("  (also called {alias:?})"),
            None => String::new(),
        };
        let _ = writeln!(out, "  {score:.3}  {whose}{name}  —  {label}{named}{cut}");
    }

    if let Some(absence) = payload["absence"].as_object() {
        let _ = writeln!(
            out,
            "  nothing: {} — {}",
            absence["code"].as_str().unwrap_or(""),
            absence["message"].as_str().unwrap_or("")
        );
    }
    out
}

/// `yidam retrieve`'s arguments (#1629).
///
/// What the arguments ask of `retrieve` is [`Options`]; the turn from one to the other was in
/// the binary and is [`RetrieveArgs::options`] now, so a unit test can hold it.
#[derive(clap::Args, Debug)]
pub struct RetrieveArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// What to search for, in words
    query: String,
    /// Number of results
    #[arg(long, default_value_t = 5)]
    k: usize,
    /// Restrict results to one class, by its name or by one of its aliases. A name no
    /// class declares or aliases is rejected rather than searched
    #[arg(long)]
    class: Option<String>,
    /// Also search these corpora, by a name `[index.remote.corpora]` declares or by a
    /// genesis hash. Only a shared remote index can answer one; `yidam index push
    /// --dry-run` lists the corpora an index holds
    #[arg(long, value_delimiter = ',', value_name = "NAME")]
    corpora: Vec<String>,
    /// Keep only rows whose declared date or number properties satisfy a predicate, in
    /// `query`'s filter grammar: `began<=1893,ended>?1893`. Rejected as `query` would
    /// reject it. Over an index it is answered from the index's typed property columns;
    /// with no index, the keyword search applies it to each candidate before ranking
    #[arg(long = "where", value_name = "PREDICATES")]
    r#where: Option<String>,
    /// How much of each hit's text to show: `snippet`, about 320 characters around the
    /// query, or `passage`, the whole passage that scored. `yidam show` reads a node whole
    #[arg(long, default_value = "snippet", value_parser = ["snippet", "passage"])]
    text: String,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl RetrieveArgs {
    /// What `retrieve` is asked for, each argument in its own field. Reads no corpus.
    pub(crate) fn options(&self) -> Options {
        Options {
            k: self.k,
            class: self.class.clone(),
            corpora: self.corpora.clone(),
            r#where: self.r#where.clone(),
            text: self.text.clone(),
            format: self.format.value,
        }
    }

    /// Run `yidam retrieve` as these arguments ask.
    pub fn run(self) -> Result<()> {
        let options = self.options();
        retrieve(self.root.as_deref(), &self.query, options)
    }
}

#[cfg(test)]
mod args_tests {
    use super::RetrieveArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: RetrieveArgs,
    }

    fn parse(argv: &[&str]) -> RetrieveArgs {
        Harness::try_parse_from(std::iter::once("retrieve").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn a_bare_query_asks_for_five_results_from_this_corpus() {
        let a = parse(&["words"]);
        assert_eq!(a.query, "words");
        let o = a.options();
        assert_eq!(o.k, 5);
        assert!(o.class.is_none() && o.corpora.is_empty() && o.r#where.is_none());
        assert_eq!(
            o.text, "snippet",
            "a hit is a snippet unless asked for (#2441)"
        );
        assert!(!o.format.is_json());
    }

    #[test]
    fn each_option_lands_in_its_own_field() {
        let o = parse(&[
            "words",
            "--k",
            "9",
            "--class",
            "concept",
            "--corpora",
            "a,b",
            "--where",
            "began<=1893",
            "--format",
            "json",
        ])
        .options();
        assert_eq!(o.k, 9);
        assert_eq!(o.class.as_deref(), Some("concept"));
        assert_eq!(o.corpora, ["a", "b"]);
        assert_eq!(o.r#where.as_deref(), Some("began<=1893"));
        assert!(o.format.is_json());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn aliases(pairs: &[(&str, &str)]) -> crate::s3vectors::Aliases {
        crate::s3vectors::Aliases::resolve(
            &pairs
                .iter()
                .map(|(n, h)| ((*n).to_string(), (*h).to_string()))
                .collect(),
        )
        .unwrap()
    }

    /// A local row and a foreign one, rendered side by side.
    ///
    /// The assertion that matters is that they are **distinguishable**: a renderer that
    /// dropped `corpus` would print two lines that look like two nodes in this repository,
    /// which is the whole failure #835's "every result says which corpus it came from" is
    /// about.
    #[test]
    fn a_foreign_row_says_whose_it_is_and_a_local_one_does_not() {
        let payload = json!({
            "scope": "across",
            "degraded": false,
            "degraded_reason": null,
            "rejected": null,
            "absence": null,
            "results": [
                {"id": "concept/funding", "path": ".yidam/corpus/concept/funding.yml",
                 "corpus": null, "class": "concept", "label": "Funding", "text": "",
                 "score": 0.8, "truncated": false},
                {"id": "yidam://3f2a9c4d1b70/node/concept/levy",
                 "path": ".yidam/corpus/concept/levy.yml", "corpus": "3f2a9c4d1b70",
                 "class": "concept", "label": "Levy", "text": "", "score": 0.7,
                 "truncated": true},
            ],
        });
        let out = render(
            "funding",
            None,
            &payload,
            &aliases(&[("ohio-budget", "3f2a9c4d1b70")]),
        );
        assert!(out.contains("scope across"), "{out}");
        assert!(
            out.contains("  0.800  concept/funding  —  Funding\n"),
            "{out}"
        );
        assert!(
            out.contains("[ohio-budget] yidam://3f2a9c4d1b70/node/concept/levy"),
            "{out}"
        );
        assert!(out.contains("text cut"), "{out}");
    }

    /// A corpus nobody named still renders — by its identity, which is what a result carries.
    #[test]
    fn an_undeclared_corpus_renders_as_its_identity() {
        let payload = json!({
            "scope": "across", "degraded_reason": null, "rejected": null, "absence": null,
            "results": [{"id": null, "path": ".yidam/catalog/x.md", "corpus": "0123456789ab",
                         "class": "paper", "label": "X", "text": "", "score": 0.5,
                         "truncated": false}],
        });
        let out = render("x", None, &payload, &aliases(&[]));
        assert!(out.contains("[0123456789ab] .yidam/catalog/x.md"), "{out}");
    }

    /// A rejection is the answer and the results are not rendered under it, because there are
    /// none and the reason is the point.
    #[test]
    fn a_rejection_is_what_a_reader_is_shown() {
        let payload = json!({
            "scope": "local", "degraded_reason": null,
            "rejected": {"code": "unknown-corpus", "message": "`ohi-budget` is neither"},
            "absence": null, "results": [],
        });
        let out = render("x", None, &payload, &aliases(&[]));
        assert!(out.contains("rejected: unknown-corpus"), "{out}");
    }

    /// A filter that reached its class through an alias says so, and a row the whole query
    /// names by an alias says which; a row without one, and a filter by name, add nothing.
    #[test]
    fn an_alias_is_shown_where_it_decided_something() {
        let payload = json!({
            "scope": "local", "degraded_reason": null, "rejected": null, "absence": null,
            "class_resolved_from": "company",
            "results": [
                {"id": "organization/uaw", "path": "p", "corpus": null,
                 "class": "organization", "label": "United Auto Workers", "text": "",
                 "score": 0.9, "truncated": false,
                 "matched_alias": {"name": "UAW"}},
                {"id": "organization/ila", "path": "p", "corpus": null,
                 "class": "organization", "label": "ILA", "text": "",
                 "score": 0.2, "truncated": false, "matched_alias": null},
            ],
        });
        let out = render("uaw", None, &payload, &aliases(&[]));
        assert!(
            out.contains("class: \"company\" is an alias of `organization`"),
            "{out}"
        );
        assert!(
            out.contains("organization/uaw  —  United Auto Workers  (also called \"UAW\")\n"),
            "{out}"
        );
        assert!(out.contains("organization/ila  —  ILA\n"), "{out}");

        let mut by_name = payload.clone();
        by_name["class_resolved_from"] = serde_json::Value::Null;
        let out = render("uaw", None, &by_name, &aliases(&[]));
        assert!(!out.contains("is an alias of"), "{out}");
    }

    /// A count of changed files reaches the reader in the text, and zero and null say nothing.
    #[test]
    fn a_stale_index_is_named_and_a_fresh_one_is_not() {
        let base = json!({"scope": "local", "degraded": false, "degraded_reason": null,
                          "rejected": null, "absence": null, "results": []});
        let mut stale = base.clone();
        stale["stale_nodes"] = json!(2);
        let out = render("x", None, &stale, &aliases(&[]));
        assert!(out.contains("index is stale: 2 corpus file(s)"), "{out}");
        for fresh in [json!(0), json!(null)] {
            let mut p = base.clone();
            p["stale_nodes"] = fresh;
            assert!(!render("x", None, &p, &aliases(&[])).contains("stale"));
        }
    }

    /// A stale dependency is named when one of its rows was shown, and not otherwise (#2349).
    #[test]
    fn a_stale_dependency_is_named_only_when_its_row_is_shown() {
        use crate::cmd::status::StaleDependency;
        let stale = [
            StaleDependency {
                name: "hydro".into(),
                reason: "behind",
            },
            StaleDependency {
                name: "absent".into(),
                reason: "behind",
            },
        ];
        let mut payload = json!({"scope": "local", "degraded": false, "degraded_reason": null,
                                 "rejected": null, "absence": null, "results": [
            {"id": "hydro::gauge/a", "path": "p", "corpus": null, "class": "gauge",
             "label": "A", "text": "", "score": 0.5, "truncated": false, "origin": "hydro"},
            {"id": "gauge/b", "path": "p", "corpus": null, "class": "gauge",
             "label": "B", "text": "", "score": 0.4, "truncated": false, "origin": null},
        ]});
        let shown = stale_dependencies_shown(&stale, &payload);
        assert_eq!(shown, ["hydro"]);
        payload["stale_dependencies"] = json!(shown);
        let out = render("x", None, &payload, &aliases(&[]));
        assert!(out.contains("index is stale for hydro:"), "{out}");
        assert!(!out.contains("absent"), "{out}");

        payload["stale_dependencies"] = json!([]);
        assert!(!render("x", None, &payload, &aliases(&[])).contains("stale"));
    }
}
