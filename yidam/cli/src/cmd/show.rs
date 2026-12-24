//! `yidam show` and `yidam claims` — one node, and the claims nodes make, in a shell (#2443).
//!
//! # Why these exist as commands
//!
//! The MCP server answered "show me this node" with `get_node` and "what does this node
//! assert, at what standing" with `claims`, and the shell had neither. An agent working in a
//! shell — which is how corpus authoring sessions mostly work — read the YAML with `cat`,
//! `sed -n` and `grep` instead, and paid for the provenance, the finding records, every link
//! and the full prose to learn a label or one edge. Over about a hundred sessions on a
//! ~4,000-node corpus that was the largest single yidam-related cost, larger than every MCP
//! result and every other CLI output combined. `neighbors`, `retrieve` and `query` exist in
//! the shell; none of them prints one known node.
//!
//! # They are the same path, not a second implementation
//!
//! Both build a [`ServerState`](crate::cmd::serve::ServerState) and call
//! [`crate::cmd::serve::tools::call`] by tool name, as `retrieve` and `covers` do. So
//! `show --format json` with no `--select` is `get_node`'s answer and `claims --format json`
//! is `claims`'s, by construction.
//!
//! `show` takes one shortcut (#2685). An id spelled `class/name` is two files, so it reads
//! those and builds the answer with `get_node`'s own function, and does not load the corpus.
//! Every other id is asked of the tool.
//!
//! `--select` is the one thing `get_node` does not have. It takes `query`'s field names
//! (`label`, `description`, `body`, `properties.<name>`) beside `get_node`'s own (`links`,
//! `aliases`, `class`, `origin`, `content`), so an agent that wants one part pays for one
//! part.

use anyhow::{bail, Result};
use serde_json::{json, Map, Value};

use crate::report::Format;

/// The fields `show --select` projects, in the order a bare `show` prints them.
///
/// `body` is `query --select body`'s name for the instance text and `content` is `get_node`'s;
/// both are accepted because an agent arriving from either will spell it that way.
/// `properties.<name>` is the open-ended one and is not listed.
pub const FIELDS: &[&str] = &[
    "id",
    "class",
    "label",
    "description",
    "links",
    "aliases",
    "origin",
    "body",
    "content",
];

/// What a bare `show` prints in text: everything but the instance text, which is the part a
/// reader of one node usually did not want and can ask for with `--select body`.
const DEFAULT_TEXT: &[&str] = &["id", "class", "label", "description", "links", "aliases"];

/// Call one read tool the way an MCP client would, and return its payload.
///
/// A tool error is a failure of the call rather than an answer — the distinction the contract
/// draws for `isError` — so it leaves as an error with the tool's own words, which since
/// contract 0.54.0 say how to recover.
fn call(state: &mut crate::cmd::serve::ServerState, tool: &str, args: &Value) -> Result<Value> {
    let envelope = crate::cmd::serve::tools::call(state, tool, args);
    let text = envelope["content"][0]["text"].as_str();
    if envelope["isError"].as_bool().unwrap_or(false) {
        bail!("{}", text.unwrap_or("the call failed"));
    }
    text.and_then(|t| serde_json::from_str(t).ok())
        .ok_or_else(|| anyhow::anyhow!("the {tool} envelope carried no JSON payload"))
}

/// `get_node`'s answer read from the node's own files, or `None` where the tool must be asked.
///
/// A corpus that keeps a record of what it is asked (`[serve] record`) is asked through the
/// tool, which is what writes the line.
fn read_alone(root: &std::path::Path, node: &str) -> Result<Option<Value>> {
    crate::paths::require_yidam_repo(root)?;
    let config = crate::config::Config::at(root);
    let serve = &config.strict()?.serve;
    if serve.record || serve.record_words {
        return Ok(None);
    }
    Ok(crate::cmd::serve::tools::get_one(root, node))
}

/// Print one node, as `get_node` answers it, projected onto `select` when it is given.
pub fn show(
    root: Option<&std::path::Path>,
    node: &str,
    select: Option<&str>,
    format: Format,
) -> Result<()> {
    let select = parse_select(select)?;
    let root = crate::paths::resolve_root(root)?;
    let payload = match read_alone(&root, node)? {
        Some(payload) => payload,
        None => {
            let mut state = crate::cmd::serve::ServerState::load(&root)?;
            call(&mut state, "get_node", &json!({ "id": node }))?
        }
    };

    let shown = match &select {
        Some(fields) => project(&payload, fields),
        None => payload,
    };
    crate::report::finish(&root, format, shown, |p| {
        print!("{}", render_node(p, select.as_deref()))
    })
}

/// `--select` as a list of fields, refused when it names one `show` cannot project.
///
/// Refused rather than answered with a null: a misspelled field is a mistake the caller can
/// fix, and a null reads as "this node has none", which is a different and wrong answer.
/// A `properties.<name>` the node lacks *is* null, as it is in `query`.
pub fn parse_select(select: Option<&str>) -> Result<Option<Vec<String>>> {
    let Some(select) = select else {
        return Ok(None);
    };
    let fields: Vec<String> = select
        .split(',')
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .collect();
    if fields.is_empty() {
        bail!(
            "--select names no field. Name one or more of {}, or properties.<name>",
            FIELDS.join(", ")
        );
    }
    for f in &fields {
        let property = f.strip_prefix("properties.").is_some_and(|n| !n.is_empty());
        if !property && !FIELDS.contains(&f.as_str()) {
            bail!(
                "--select names {f:?}, which show cannot project. Name one or more of {}, \
                 or properties.<name>",
                FIELDS.join(", ")
            );
        }
    }
    Ok(Some(fields))
}

/// `get_node`'s payload, cut down to `fields`. Pure, so the projection is held against a
/// fixture without a corpus.
///
/// `id` is always carried, selected or not: a projection that came back as `{"label": …}`
/// would not say which node it is, and the caller may have asked by an alias.
pub fn project(payload: &Value, fields: &[String]) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), payload["id"].clone());
    let properties = properties_of(payload["content"].as_str().unwrap_or(""));
    for f in fields {
        let value = match f.as_str() {
            "body" => payload["content"].clone(),
            other => match other.strip_prefix("properties.") {
                Some(name) => properties
                    .as_ref()
                    .and_then(|p| p.get(name))
                    .cloned()
                    .unwrap_or(Value::Null),
                None => payload[other].clone(),
            },
        };
        out.insert(f.clone(), value);
    }
    Value::Object(out)
}

/// The node's `properties:` mapping, as JSON. `None` when the text is not a YAML mapping
/// that carries one — a markdown node, or a node with no properties.
fn properties_of(content: &str) -> Option<Map<String, Value>> {
    let doc = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(content).ok()?;
    let props = doc.get("properties")?;
    match serde_json::to_value(props).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// The text rendering of one node or its projection.
///
/// A single selected field prints its value alone, with no name in front, so
/// `yidam show concept/x --select body` is the file's text and pipes the way `cat` did.
pub fn render_node(payload: &Value, select: Option<&[String]>) -> String {
    use std::fmt::Write as _;
    if let Some([only]) = select {
        let mut out = plain(&payload[only.as_str()]);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        return out;
    }
    let fields: Vec<String> = match select {
        Some(fields) => std::iter::once("id".to_string())
            .chain(fields.iter().filter(|f| *f != "id").cloned())
            .collect(),
        None => DEFAULT_TEXT.iter().map(|f| f.to_string()).collect(),
    };
    let mut out = String::new();
    for f in &fields {
        let value = &payload[f.as_str()];
        match (f.as_str(), value) {
            ("links", Value::Array(links)) => {
                let _ = writeln!(out, "links:");
                if links.is_empty() {
                    let _ = writeln!(out, "  (none)");
                }
                for l in links {
                    let _ = writeln!(
                        out,
                        "  {} -> {}",
                        l["relationship"].as_str().unwrap_or(""),
                        l["target"].as_str().unwrap_or("")
                    );
                }
            }
            ("aliases", Value::Array(aliases)) => {
                if aliases.is_empty() && select.is_none() {
                    continue;
                }
                let names: Vec<String> = aliases
                    .iter()
                    .map(|a| match a["kind"].as_str() {
                        Some(kind) => format!("{} ({kind})", a["name"].as_str().unwrap_or("")),
                        None => a["name"].as_str().unwrap_or("").to_string(),
                    })
                    .collect();
                let _ = writeln!(out, "aliases: {}", names.join(", "));
            }
            (_, Value::String(s)) if s.contains('\n') => {
                let _ = writeln!(out, "{f}: |");
                for line in s.lines() {
                    let _ = writeln!(out, "  {line}");
                }
            }
            _ => {
                let _ = writeln!(out, "{f}: {}", plain(value));
            }
        }
    }
    if select.is_none() {
        let _ = writeln!(
            out,
            "(the full text: --select body; one property: --select properties.<name>)"
        );
    }
    out
}

/// A JSON value as a reader would write it: a string without its quotes, null as nothing.
fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// What `yidam claims` asks for.
pub struct ClaimsOptions<'a> {
    pub node: Option<&'a str>,
    pub standing: Option<&'a str>,
    pub class: Option<&'a str>,
    pub k: usize,
    pub format: Format,
}

/// Print the claims the corpus makes, as the MCP `claims` tool answers.
pub fn claims(root: Option<&std::path::Path>, opts: ClaimsOptions<'_>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let mut state = crate::cmd::serve::ServerState::load(&root)?;

    // The tool has no rejection channel, so a `node` that names nothing filters to no claims
    // and reads as "this node asserts nothing". In a shell that is the wrong answer to a typo:
    // ask `get_node` first, whose refusal names the nearest id, and only then filter.
    let node = match opts.node {
        Some(id) => Some(
            call(&mut state, "get_node", &json!({ "id": id }))?["id"]
                .as_str()
                .unwrap_or(id)
                .to_string(),
        ),
        None => None,
    };
    let args = json!({
        "node": node,
        "standing": opts.standing,
        "class": opts.class,
        "k": opts.k,
    });
    // Nulls are dropped: the tool's schema refuses an argument of the wrong type, and an
    // absent filter is spelled by leaving the key out.
    let args = Value::Object(
        args.as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    );
    let payload = call(&mut state, "claims", &args)?;
    crate::report::finish(&root, opts.format, payload, |p| {
        print!("{}", render_claims(p))
    })
}

/// The text rendering of a `claims` answer: one claim to a line with its standing first, then
/// where it was made, then the count — `total` beside `returned`, because "5 claims" and
/// "5 of 41" license different next actions.
pub fn render_claims(payload: &Value) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for c in payload["claims"].as_array().into_iter().flatten() {
        let standing = c["standing"].as_str().unwrap_or("");
        let qualifier = c["qualifier"]
            .as_str()
            .map(|q| format!(" {q}"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "[{standing}{qualifier}] {}",
            c["text"].as_str().unwrap_or("")
        );
        let place = match (c["relationship"].as_str(), c["target"].as_str()) {
            (Some(rel), Some(target)) => format!("edge {rel} -> {target}"),
            _ => match c["property"].as_str() {
                Some(p) => format!("{} {p}", c["scope"].as_str().unwrap_or("")),
                None => c["scope"].as_str().unwrap_or("").to_string(),
            },
        };
        let _ = writeln!(out, "    {} · {place}", c["node"].as_str().unwrap_or(""));
    }
    let returned = payload["returned"].as_u64().unwrap_or(0);
    let total = payload["total"].as_u64().unwrap_or(0);
    if returned < total {
        let _ = writeln!(out, "{returned} of {total} claims (--k for more)");
    } else {
        let _ = writeln!(out, "{total} claims");
    }
    out
}

/// `yidam show`'s arguments.
#[derive(clap::Args, Debug)]
pub struct ShowArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Node id, e.g. `concept/tailwater` or `concept/tailwater.yml`
    node: String,
    /// Fields to print, comma-separated: id, class, label, description, links, aliases,
    /// origin, body (or content), properties.<name>
    #[arg(long)]
    select: Option<String>,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl ShowArgs {
    /// Run `yidam show` as these arguments ask.
    pub fn run(self) -> Result<()> {
        show(
            self.root.as_deref(),
            &self.node,
            self.select.as_deref(),
            self.format.value,
        )
    }
}

/// `yidam claims`'s arguments.
#[derive(clap::Args, Debug)]
pub struct ClaimsArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Only the claims one node makes, e.g. `concept/tailwater`
    #[arg(long)]
    node: Option<String>,
    /// Only claims made at this standing
    #[arg(long, value_parser = ["verified", "inference", "open"])]
    standing: Option<String>,
    /// Only claims made by nodes of this class, by its name or one of its aliases
    #[arg(long)]
    class: Option<String>,
    /// Maximum claims to print
    #[arg(long, default_value_t = 50)]
    k: usize,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl ClaimsArgs {
    /// Run `yidam claims` as these arguments ask.
    pub fn run(self) -> Result<()> {
        claims(
            self.root.as_deref(),
            ClaimsOptions {
                node: self.node.as_deref(),
                standing: self.standing.as_deref(),
                class: self.class.as_deref(),
                k: self.k,
                format: self.format.value,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node() -> Value {
        json!({
            "id": "concept/tailwater",
            "origin": null,
            "class": "concept",
            "label": "Tailwater",
            "description": "Water below a dam.",
            "content": "class: concept\nlabel: Tailwater\nproperties:\n  datum: NAVD88\n  depth: 4\n",
            "links": [{"target": "gauge/g.yml", "relationship": "reads"}],
            "aliases": [],
        })
    }

    fn sel(s: &str) -> Vec<String> {
        parse_select(Some(s)).unwrap().unwrap()
    }

    /// #2685: the two files `show` reads give the answer the loaded server gives, for every node
    /// of a corpus with nested nodes, aliases of both kinds and a node of an undeclared class.
    #[test]
    fn a_node_read_alone_is_the_node_the_tool_answers_with() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let corpus = crate::paths::yidam_corpus_dir(root);
        for (rel, text) in [
            (
                "org.ont.yml",
                "class: org\nalias_properties: [ticker]\nproperties:\n  - {name: ticker, type: string, description: d}\n",
            ),
            (
                "org/acme.yml",
                "class: org\nlabel: Acme\naliases: [Acme Co]\nproperties:\n  ticker: ACM\nlinks:\n  - {target: sub/unit.yml, relationship: owns}\n  - {target: ../../catalog/s.md, relationship: cites}\n",
            ),
            ("org/sub/unit.yml", "class: org\nlabel: Unit\n"),
            ("loose/x.yml", "class: loose\nlabel: X\naliases: [Y]\n"),
            ("org/bad.yml", "label: \"unclosed\n"),
        ] {
            let path = corpus.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let mut state = crate::cmd::serve::ServerState::load(root).unwrap();
        let ids: Vec<String> = state.nodes.iter().map(|n| n.id.clone()).collect();
        assert_eq!(ids.len(), 4, "{ids:?}");
        for id in &ids {
            let alone = crate::cmd::serve::tools::get_one(root, id);
            let served = call(&mut state, "get_node", &json!({ "id": id })).unwrap();
            assert_eq!(alone, Some(served), "{id}");
        }
        let acme = crate::cmd::serve::tools::get_one(root, "org/acme").unwrap();
        assert_eq!(
            acme["aliases"],
            json!([{"name": "Acme Co"}, {"name": "ACM"}])
        );

        // Not settled here, and so asked of the tool. The third opens a file on a disk that
        // folds case, and no node has that id.
        for id in [
            "org/nope",
            "org",
            "Org/Acme",
            "org.ont",
            "org/../org/acme",
            "upstream::org/acme",
        ] {
            assert_eq!(crate::cmd::serve::tools::get_one(root, id), None, "{id}");
        }
    }

    #[test]
    fn a_projection_carries_the_id_and_only_what_was_selected() {
        let p = project(&node(), &sel("label,links"));
        assert_eq!(
            p,
            json!({
                "id": "concept/tailwater",
                "label": "Tailwater",
                "links": [{"target": "gauge/g.yml", "relationship": "reads"}],
            })
        );
    }

    #[test]
    fn body_is_the_instance_text_under_the_name_query_gives_it() {
        let p = project(&node(), &sel("body"));
        assert_eq!(p["body"], node()["content"]);
    }

    #[test]
    fn a_property_is_read_from_the_instance_and_a_missing_one_is_null() {
        let p = project(
            &node(),
            &sel("properties.datum,properties.depth,properties.none"),
        );
        assert_eq!(p["properties.datum"], "NAVD88");
        assert_eq!(p["properties.depth"], 4);
        assert_eq!(p["properties.none"], Value::Null);
    }

    #[test]
    fn a_field_show_cannot_project_is_refused_with_the_ones_it_can() {
        let e = parse_select(Some("label,lables")).unwrap_err().to_string();
        assert!(e.contains("\"lables\""), "{e}");
        assert!(e.contains("label, description"), "{e}");
        assert!(parse_select(Some("properties.")).is_err());
        assert!(parse_select(Some(" , ")).is_err());
        assert_eq!(parse_select(None).unwrap(), None);
    }

    #[test]
    fn one_selected_field_prints_bare_so_body_pipes_like_cat() {
        let s = sel("body");
        let out = render_node(&project(&node(), &s), Some(&s));
        assert_eq!(out, node()["content"].as_str().unwrap());
    }

    #[test]
    fn a_bare_show_prints_the_edges_and_says_how_to_get_the_text() {
        let out = render_node(&node(), None);
        assert!(out.starts_with("id: concept/tailwater\n"), "{out}");
        assert!(out.contains("label: Tailwater\n"), "{out}");
        assert!(out.contains("links:\n  reads -> gauge/g.yml\n"), "{out}");
        assert!(!out.contains("aliases"), "{out}");
        assert!(!out.contains("NAVD88"), "{out}");
        assert!(out.contains("--select body"), "{out}");
    }

    #[test]
    fn claims_render_standing_first_and_say_how_many_were_cut() {
        let p = json!({
            "claims": [
                {"text": "Tailwater reads the gauge.", "standing": "verified", "qualifier": null,
                 "scope": "statement", "property": "description", "relationship": null,
                 "target": null, "node": "concept/tailwater", "class": "concept"},
                {"text": "concept/tailwater →[reads]→ gauge/g", "standing": "open",
                 "qualifier": "as proposed", "scope": "edge", "property": null,
                 "relationship": "reads", "target": "gauge/g.yml",
                 "node": "concept/tailwater", "class": "concept"},
            ],
            "returned": 2, "total": 7,
        });
        let out = render_claims(&p);
        assert!(
            out.starts_with("[verified] Tailwater reads the gauge.\n"),
            "{out}"
        );
        assert!(
            out.contains("    concept/tailwater · statement description\n"),
            "{out}"
        );
        assert!(
            out.contains("[open as proposed] concept/tailwater"),
            "{out}"
        );
        assert!(out.contains("· edge reads -> gauge/g.yml\n"), "{out}");
        assert!(out.ends_with("2 of 7 claims (--k for more)\n"), "{out}");
    }
}
