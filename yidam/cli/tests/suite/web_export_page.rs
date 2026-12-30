//! The exported page is a corpus somebody can read (#2659).
//!
//! It was not one. The page read each node's YAML itself, one `key: value` line at a time, so
//! every example's descriptions showed as `|`, its properties not at all, no relationship was
//! named and no source was in the export. Every test was green, because none ran the page.
//!
//! - **The data is the corpus.** What the exporter writes into the page is compared, over every
//!   example, with the files read by `yidam_core::yaml` and with what `yidam claims` serves.
//! - **The page shows the data.** Each example's page is booted under node against a document
//!   just large enough to boot it, every entry is opened, and what the panel holds is graded.
//! - **Corpus text stays text.** The same, over a corpus written to break out of it.
//! - **Nothing leaves the page unasked.** The same run counts what was fetched and imported.
//!
//! **What this does not hold:** how any of it looks. No stylesheet is applied here.

use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use crate::common::{self, examples, repo_root, tracked_under};

pub(super) fn node(dir: &Path, script: &str) -> Value {
    let out = Command::new("node")
        .arg(dir.join(script))
        .output()
        .unwrap_or_else(|e| panic!("could not run `node` ({e}); `mise.toml` provisions it"));
    assert!(
        out.status.success(),
        "{script} failed under node:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{script} printed something other than JSON ({e}):\n{}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

/// Boots an exported page. `argv[2]` is the export; prints what the page showed.
///
/// The document is the least that boots it: elements by id from `index.html`, and the handful
/// of DOM calls `main.js` makes. A call it lacks throws, and the test says which.
const BOOT: &str = r#"
import { readFileSync, writeFileSync } from 'node:fs';
import { gunzipSync, gzipSync } from 'node:zlib';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const site = JSON.parse(readFileSync(new URL('./site.json', import.meta.url)));
const here = new URL('.', import.meta.url).pathname;

class Node {
  constructor(tag, text = '') { Object.assign(this, { tag, text, children: [], on: {}, attrs: {}, classes: new Set() }); }
  get classList() {
    const c = this.classes;
    return { add: (x) => c.add(x), remove: (x) => c.delete(x), contains: (x) => c.has(x),
             toggle: (x, on = !c.has(x)) => (on ? c.add(x) : c.delete(x)) };
  }
  set className(v) { this.classes = new Set(v.split(' ')); }
  get textContent() { return this.text + this.children.map((c) => c.textContent).join(''); }
  set textContent(v) { this.children = []; this.text = String(v); }
  adopt(c) { const n = c instanceof Node ? c : new Node('#text', String(c)); n.parent = this; return n; }
  append(...cs) { this.children.push(...cs.map((c) => this.adopt(c))); }
  replaceChildren(...cs) { this.text = ''; this.children = []; this.append(...cs); }
  remove() { this.parent.children = this.parent.children.filter((c) => c !== this); }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(k, f) { (this.on[k] ??= []).push(f); }
  focus() {}
  // The page puts corpus text in as text. Any of these would make it markup.
  set innerHTML(_) { throw new Error('innerHTML'); }
  set outerHTML(_) { throw new Error('outerHTML'); }
  insertAdjacentHTML() { throw new Error('insertAdjacentHTML'); }
  all(test) { return this.children.flatMap((c) => [...(test(c) ? [c] : []), ...c.all(test)]); }
  querySelector(s) { return this.all((n) => (s[0] === '.' ? n.classes.has(s.slice(1)) : n.tag === s))[0] ?? null; }
  async click() {
    for (const f of this.on.click ?? []) await f({ preventDefault() {} });
    if (this.href?.startsWith('#')) location.hash = this.href;
  }
}

const html = readFileSync(join(site.dir, 'index.html'), 'utf8');
const byId = new Map();
for (const m of html.matchAll(/<(\w+)([^>]*\sid="([^"]+)"[^>]*)>/g)) {
  const n = new Node(m[1]);
  n.className = /class="([^"]*)"/.exec(m[2])?.[1] ?? '';
  n.value = '';
  byId.set(m[3], n);
}
const column = new Node('div');
column.classes.add('column');
byId.get('main').append(column);

// A script element holds what a browser would give it: everything up to the first `</script`.
const inlined = (id) => new RegExp(`id="${id}">([\\s\\S]*?)</script`, 'i').exec(html)[1];
byId.get('corpus-data').textContent = inlined('corpus-data');
const config = JSON.parse(inlined('web-config'));
const asked = { fetched: [], imported: [] };
globalThis.imported = (what) => asked.imported.push(what);
const stub = (name, body) => {
  writeFileSync(join(here, `${name}.mjs`), `imported('${name}');\n${body}`);
  return pathToFileURL(join(here, `${name}.mjs`)).href;
};
config.cdn = {
  arrow: stub('arrow', `export const tableFromIPC = () => ({ numRows: 1,
    getChild: () => ({ type: { listSize: 1 } }),
    get: () => ({ path: '.yidam/corpus/${site.near}.yml', class: 'c', label: 'near', text: 't',
                  vector: { toArray: () => [1] } }) });`),
  transformers: stub('transformers', `export const pipeline = async () => async () => ({ data: [1] });`),
  webllm: stub('webllm', `export const CreateMLCEngine = async () => ({ chat: { completions: { create: async ({ messages }) => {
    globalThis.prompted = messages; return [{ choices: [{ delta: { content: 'an answer' } }] }]; } } } });`),
};
let bundle = readFileSync(join(site.dir, 'bundle.yiz'));
if (site.indexed) {
  config.embed_config = { model_id: 'test/model', model_file: 'model.onnx', pooling: 'mean', normalize: true };
  const header = Buffer.alloc(512);
  header.write('index/corpus.arrow');
  header.write('00000000004', 124);
  header.write('0', 156);
  bundle = gzipSync(Buffer.concat([header, Buffer.alloc(512), gunzipSync(bundle)]));
}
byId.get('web-config').textContent = JSON.stringify(config);

let hash = site.hash ?? '';
const listeners = {};
const later = [];
Object.defineProperty(globalThis, 'navigator', { value: { gpu: {} }, configurable: true });
globalThis.location = {
  get hash() { return hash; },
  set hash(v) {
    const next = v === '' || v === '#' ? '' : v.startsWith('#') ? v : `#${v}`;
    if (next === hash) return;
    hash = next;
    later.push(...(listeners.hashchange ?? []));
  },
};
globalThis.window = { addEventListener: (k, f) => (listeners[k] ??= []).push(f) };
const made = new Set();
globalThis.document = {
  getElementById: (id) => byId.get(id) ?? null,
  createElement: (tag) => { made.add(tag); return new Node(tag); },
  createElementNS: (_, tag) => new Node(tag),
  createTextNode: (text) => new Node('#text', text),
};
globalThis.fetch = async (url) => {
  asked.fetched.push(url);
  if (site.offline) throw new Error('Failed to fetch');
  return { ok: true, arrayBuffer: async () => bundle.buffer.slice(bundle.byteOffset, bundle.byteOffset + bundle.length) };
};
const settle = async (ms = 20) => {
  await new Promise((r) => setTimeout(r, ms));
  while (later.length) later.shift()();
};

await import(pathToFileURL(join(site.dir, 'assets/main.js')).href.replace(/main\.js$/, 'main.mjs'));
await settle();

const $ = (id) => byId.get(id);
const links = (n) => n.all((c) => c.tag === 'a' && c.href?.startsWith('#')).map((a) => a.href);
const edges = () => $('detail').all((c) => c.classes.has('rel')).map((r) => [r.textContent, r.parent.children[1].textContent]);
// The panel's own words, or a closed group's: the file as written repeats every other part.
const shown = (group) => $('detail').children
  .filter((c) => (group ? c.tag === 'details' && c.textContent.startsWith(group) : c.tag !== 'details'))
  .map((c) => c.textContent).join('\n');
// Every link drawn inside a stretch of prose: its words, and where it leads.
const said = () => $('detail').all((c) => c.classes.has('prose'))
  .flatMap((c) => c.all((a) => a.tag === 'a')).map((a) => [a.textContent, a.href]);
const panel = () => ({ open: $('panel').classes.has('open'), text: shown(''), edges: edges(), links: links($('detail')), said: said(),
                       claims: $('detail').all((c) => c.parent.tag === 'p' && c.classes.has('marker')).length,
                       fields: $('detail').all((c) => c.tag === 'dt').map((t) => [t.textContent, t.parent.children[t.parent.children.indexOf(t) + 1].textContent]),
                       stated: shown('claims ·'), written: shown('the file as written') });
const opening = { ...asked, fetched: [...asked.fetched], imported: [...asked.imported], panel: panel() };
const browse = links($('browse'));

const hrefs = new Set();
const opened = {};
for (const a of $('browse').all((c) => c.tag === 'a')) {
  await a.click();
  await settle(0);
  opened[hash] = panel();
  for (const l of $('detail').all((c) => c.tag === 'a')) hrefs.add(l.href);
}
location.hash = '#no-such/node';
await settle(0);
const missing = panel();
await $('panel-close').click();
await settle(0);
const closed = { open: panel().open, hash };

$('query').value = site.query;
for (const f of $('query').on.input) f();
await settle(300);
const results = { links: links($('results')), anchors: $('results').all((c) => c.tag === 'a').length, text: $('results').textContent, browseHidden: $('browse').classes.has('hidden') };
const before = { fetched: [...asked.fetched], imported: [...asked.imported] };
const offer = $('semantic').all((c) => c.tag === 'button')[0];
const semantic = { offered: !!offer, note: $('semantic').textContent };
if (offer && !site.skip_semantic) {
  await offer.click();
  await settle();
  semantic.after = { fetched: [...asked.fetched], imported: [...asked.imported] };
  semantic.results = links($('results'));
}
let chat = null;
if (site.ask) {
  const button = $('chat').all((c) => c.tag === 'button')[0];
  const consent = $('chat').textContent;
  await button.click();
  const input = $('chat').all((c) => c.tag === 'input')[0];
  input.value = site.ask;
  for (const f of input.on.keydown) f({ key: 'Enter' });
  await settle();
  chat = { consent, prompt: globalThis.prompted, imported: [...asked.imported], text: $('chat').textContent };
}
console.log(JSON.stringify({ opening, browse, opened, missing, closed, results, before, semantic, chat,
                             made: [...made], hrefs: [...hrefs], header: $('header-domain').textContent }));
"#;

struct Page {
    _scratch: tempfile::TempDir,
    /// The corpus as the exporter wrote it into the page.
    data: Value,
    /// What the page put in its document.
    shown: Value,
    /// `yidam claims` over the same corpus.
    claims: Vec<Value>,
}

/// Export `name` with the binary under test and boot the page it wrote.
fn boot(name: &str, extra: Value) -> Page {
    open(&repo_root().join("examples").join(name), extra)
}

/// The same for the corpus at `source`.
fn open(source: &Path, extra: Value) -> Page {
    let repo = common::stage(source, "genesis: a page to read");
    let scratch = tempfile::tempdir().unwrap();
    let out = scratch.path().join("site");
    common::run(
        repo.path(),
        &["export", "--format", "web", "--out", out.to_str().unwrap()],
    )
    .ok();
    let shown = show(scratch.path(), &out, extra);
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    let (_, rest) = html.split_once("id=\"corpus-data\">").unwrap();
    let data = serde_json::from_str(rest.split_once("</script").unwrap().0).unwrap();
    let report = common::run(
        repo.path(),
        &["claims", "--format", "json", "--k", "100000"],
    );
    let report: Value = serde_json::from_str(&report.ok().stdout).unwrap();
    Page {
        _scratch: scratch,
        data,
        shown,
        claims: report["claims"].as_array().unwrap().clone(),
    }
}

/// Boot the page exported to `out`, working in `scratch`, and answer with what it showed.
pub(super) fn show(scratch: &Path, out: &Path, extra: Value) -> Value {
    // Node reads a module by its extension; a browser reads it by the `type` in the page.
    std::fs::copy(out.join("assets/main.js"), out.join("assets/main.mjs")).unwrap();
    let mut site = serde_json::json!({ "dir": out, "query": "the", "near": "" });
    for (k, v) in extra.as_object().unwrap() {
        site[k] = v.clone();
    }
    std::fs::write(scratch.join("site.json"), site.to_string()).unwrap();
    std::fs::write(scratch.join("boot.mjs"), BOOT).unwrap();
    node(scratch, "boot.mjs")
}

fn strings(v: &Value) -> Vec<&str> {
    v.as_array()
        .unwrap_or_else(|| panic!("expected an array, got {v}"))
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect()
}

/// `[{name, value}]` as the data holds them, against the mapping a file wrote.
fn same_entries(entries: &Value, written: &Value, skip: &[&str], at: &str) {
    let written: Vec<(&String, &Value)> = written
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| !skip.contains(&k.as_str()))
        .collect();
    let entries = entries
        .as_array()
        .unwrap_or_else(|| panic!("{at}: {entries}"));
    assert_eq!(entries.len(), written.len(), "{at}: {entries:?}");
    for (name, value) in written {
        assert!(
            entries
                .iter()
                .any(|e| e["name"] == **name && e["value"] == *value),
            "{at}: `{name}` is not {value} in {entries:?}"
        );
    }
}

/// Words the page must show for a scalar or for every scalar inside a list or a mapping. Text
/// is cut at its first piece of markdown, which the page draws rather than prints.
fn words(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|v| words(v, out)),
        Value::Object(map) => map.values().for_each(|v| words(v, out)),
        Value::String(s) => out.push(
            s.trim()
                .chars()
                .take_while(|c| !"*[`_\n#|>-".contains(*c))
                .collect::<String>()
                .trim()
                .to_string(),
        ),
        Value::Null => {}
        other => out.push(other.to_string()),
    }
}

/// Every named field the data holds has a row in the panel, with its value in it.
fn shows_entries(panel: &Value, entries: &Value, at: &str) {
    let rows = panel["fields"].as_array().unwrap();
    for entry in entries.as_array().unwrap() {
        let name = entry["name"].as_str().unwrap().replace('_', " ");
        let mut expected = Vec::new();
        words(&entry["value"], &mut expected);
        assert!(
            rows.iter().any(|r| r[0] == name.as_str()
                && expected
                    .iter()
                    .all(|w| r[1].as_str().unwrap().contains(w.as_str()))),
            "{at}: `{name}` with {expected:?} is not shown in {rows:?}"
        );
    }
}

fn find<'a>(list: &'a Value, id: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("the page's data has no `{id}`"))
}

/// The claims one node makes, as `(standing, scope, words)`, sorted. The words of a node's own
/// standing differ by surface, the property here and the label in `yidam claims`.
fn standings<'a>(claims: impl IntoIterator<Item = &'a Value>) -> Vec<[String; 3]> {
    let mut out: Vec<[String; 3]> = claims
        .into_iter()
        .filter(|c| c["scope"] != "edge")
        .map(|c| {
            let key = if c["scope"] == "node" {
                "property"
            } else {
                "text"
            };
            [&c["standing"], &c["scope"], &c[key]].map(|v| v.as_str().unwrap().to_string())
        })
        .collect();
    out.sort();
    out
}

/// One node's data against its file, and its panel against its data.
fn check_node(page: &Page, id: &str, written: &Value, text: &str) -> usize {
    let data = find(&page.data["nodes"], id);
    let panel = &page.shown["opened"][format!("#{id}")];
    assert_eq!(panel["open"], true, "nothing opens {id}");
    let shows = panel["text"].as_str().unwrap();

    assert_eq!(data["class"], id.split('/').next().unwrap(), "{id}");
    assert_eq!(data["label"], written["label"], "{id}");
    assert_eq!(data["description"], written["description"], "{id}");
    assert_eq!(data["text"], text, "{id}");
    let mut expected = Vec::new();
    words(&written["description"], &mut expected);
    expected.push(written["label"].as_str().unwrap().to_string());
    for w in &expected {
        assert!(shows.contains(w.as_str()), "{id}: {w:?} is not in {shows}");
    }

    assert!(panel["written"].as_str().unwrap().contains(text), "{id}");

    same_entries(&data["properties"], &written["properties"], &[], id);
    for p in data["properties"].as_array().unwrap() {
        assert!(p["type"].is_string(), "{id}: {p} lost its declared type");
    }
    shows_entries(panel, &data["properties"], id);
    let named = ["class", "label", "description", "properties", "links"];
    same_entries(&data["fields"], written, &named, id);
    shows_entries(panel, &data["fields"], id);

    let served = page.claims.iter().filter(|c| c["node"] == id);
    let claims = data["claims"].as_array().unwrap();
    assert_eq!(standings(claims), standings(served), "{id}");
    let stated = panel["stated"].as_str().unwrap();
    for claim in claims {
        let tag = format!("[{}", claim["standing"].as_str().unwrap());
        let words = claim["text"].as_str().unwrap();
        assert!(
            stated.contains(&tag) && stated.contains(words),
            "{id}: {claim} is not in {stated}"
        );
    }

    let links = written["links"].as_array().unwrap();
    let edges = data["links"].as_array().unwrap();
    assert_eq!(edges.len(), links.len(), "{id}");
    let mut cited = 0;
    for ((link, edge), row) in links
        .iter()
        .zip(edges)
        .zip(panel["edges"].as_array().unwrap())
    {
        assert_eq!(edge["relationship"], link["relationship"], "{id}");
        assert_eq!(row[0], link["relationship"], "{id}");
        same_entries(&edge["fields"], link, &["target", "relationship"], id);
        shows_entries(panel, &edge["fields"], id);

        let target = edge["target"].as_str().unwrap();
        let (kind, wanted, end) = match link["target"].as_str().unwrap() {
            t if t.contains("/catalog/") => {
                cited += 1;
                let entry = format!("catalog/{}", t.rsplit('/').next().unwrap());
                let label = find(&page.data["sources"], &entry)["label"].clone();
                ("source", entry, label)
            }
            t if t.ends_with(".ont.yml") => {
                let class = t.rsplit('/').next().unwrap().replace(".ont.yml", "");
                ("class", class.clone(), json!(format!("{class} (class)")))
            }
            t => {
                let t = t.trim_end_matches(".yml");
                let (dir, name) = t.rsplit_once('/').unwrap_or((".", t));
                let class = match dir.rsplit('/').next().unwrap() {
                    "." => data["class"].as_str().unwrap(),
                    class => class,
                };
                let to = format!("{class}/{name}");
                let label = find(&page.data["nodes"], &to)["label"].clone();
                ("node", to, label)
            }
        };
        assert_eq!(
            (&edge["kind"], target),
            (&json!(kind), wanted.as_str()),
            "{id}"
        );
        assert_eq!(row[1], end, "{id}: the end of {edge}");
        if kind != "class" {
            assert!(
                strings(&panel["links"]).contains(&format!("#{target}").as_str()),
                "{id}: {edge} opens nothing"
            );
            let back = &page.shown["opened"][format!("#{target}")]["edges"];
            assert!(
                back.as_array()
                    .unwrap()
                    .contains(&json!([link["relationship"], data["label"]])),
                "{target} does not say {id} links to it: {back}"
            );
        }
    }
    cited
}

fn check_source(page: &Page, id: &str, text: &str) {
    let (front, body) = text
        .strip_prefix("---\n")
        .and_then(|r| r.split_once("\n---\n"))
        .unwrap_or_else(|| panic!("{id} has no frontmatter"));
    let written: Value = yidam_core::yaml::from_str(front).unwrap();
    let data = find(&page.data["sources"], id);
    let panel = &page.shown["opened"][format!("#{id}")];
    assert_eq!(panel["open"], true, "nothing opens {id}");
    assert_eq!(data["description"], written["description"], "{id}");
    assert_eq!(data["text"], text, "{id}");
    assert_eq!(data["body"].as_str().unwrap().trim(), body.trim(), "{id}");
    same_entries(&data["fields"], &written, &["name", "description"], id);
    shows_entries(panel, &data["fields"], id);

    let mut expected = vec![data["label"].as_str().unwrap().to_string()];
    words(&written["description"], &mut expected);
    expected.extend(
        body.lines()
            .find_map(|l| l.strip_prefix("# ").map(str::to_string)),
    );
    let shows = panel["text"].as_str().unwrap();
    for w in expected {
        assert!(shows.contains(&w), "{id}: {w:?} is not in {shows}");
    }
}

/// Over every example: the data holds each file's fields as the CLI reads them, each entry opens
/// from the list and shows them, and the page asks nothing of anybody.
#[test]
fn every_example_opens_as_a_page_a_visitor_can_read() {
    let root = repo_root();
    let (mut nodes, mut cited) = (0, 0);
    for name in examples() {
        let page = boot(&name, json!({}));
        assert_eq!(
            page.shown["before"],
            json!({ "fetched": [], "imported": [] }),
            "{name}"
        );
        assert_eq!(
            page.shown["semantic"]["offered"], false,
            "{name} has no index to offer"
        );

        let prefix = format!("examples/{name}/.yidam/");
        let mut expected = 0;
        for rel in tracked_under(&root, &prefix) {
            let under = rel.strip_prefix(&prefix).unwrap();
            let text = || std::fs::read_to_string(root.join(&*rel)).unwrap();
            if under.starts_with("catalog/") && !under.ends_with("README.md") {
                check_source(&page, under, &text());
            } else if let Some(id) = under
                .strip_prefix("corpus/")
                .filter(|p| !p.ends_with(".ont.yml"))
                .and_then(|p| p.strip_suffix(".yml"))
            {
                let text = text();
                let written = yidam_core::yaml::from_str(&text).unwrap();
                cited += check_node(&page, id, &written, &text);
                nodes += 1;
            } else {
                continue;
            }
            expected += 1;
        }
        let count = |key: &str| page.data[key].as_array().unwrap().len();
        assert_eq!(count("nodes") + count("sources"), expected, "{name}");
        assert_eq!(
            strings(&page.shown["browse"]).len(),
            expected,
            "{name}: the list before a search is not the whole corpus"
        );
    }
    assert!(nodes > 90 && cited > 60, "{nodes} nodes, {cited} citations");
}

/// Shapes the examples do not use, and text written to be taken for markup, in every place a
/// corpus can put it. YAML the page's own reader could not read is here too.
#[test]
fn corpus_text_is_shown_as_the_text_it_is() {
    const EVIL: &str = "</script><script>alert(1)</script><img src=x onerror=alert(1)>";
    let source = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let path = source.path().join(".yidam").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("config.toml", "");
    write(
        "corpus/concept.ont.yml",
        "class: concept\nlabel: Concept\nproperties:\n  - name: count\n    type: number\n",
    );
    write(
        "corpus/concept/evil.yml",
        &format!(
            "class: concept\nlabel: 'L {EVIL}'\ndescription: &d |\n  D {EVIL} [open]\n\n  \
             [go](javascript:alert(1)) and `C {EVIL}`\nproperties:\n  count: 3\n  \
             'K {EVIL}': 'V {EVIL}'\n  url: 'javascript:alert(1)'\n  again: *d\n  \
             flow: {{b: [1, two], a: null}}\nextra: 'X {EVIL}'\nlinks:\n  \
             - target: ../../catalog/s.md\n    relationship: 'R {EVIL}'\n    note: 'N {EVIL}'\n  \
             - target: 'gone {EVIL}.yml'\n    relationship: cites\n"
        ),
    );
    write("corpus/concept/broken.yml", &format!("label: \"B {EVIL}\n"));
    write(
        "catalog/s.md",
        &format!(
            "---\nname: 'S {EVIL}'\nurl: 'data:text/html,{EVIL}'\n---\n# H {EVIL}\n\nT {EVIL}\n"
        ),
    );
    let page = open(source.path(), json!({ "query": "alert" }));

    let evil = &page.shown["opened"]["#concept/evil"];
    let shows = evil["text"].as_str().unwrap();
    for at in ["L", "D", "C", "R", "S"] {
        let whole = format!("{at} {EVIL}");
        assert!(shows.contains(&whole), "{whole} is not in {shows}");
    }
    let rows = evil["fields"].as_array().unwrap();
    for row in [
        ["count".to_string(), "3".into()],
        [format!("K {EVIL}"), format!("V {EVIL}")],
        ["url".into(), "javascript:alert(1)".into()],
        ["extra".into(), format!("X {EVIL}")],
        ["note".into(), format!("N {EVIL}")],
    ] {
        assert!(rows.contains(&json!(row)), "{row:?} is not in {rows:?}");
    }
    let data = find(&page.data["nodes"], "concept/evil");
    assert_eq!(
        data["properties"][3]["value"], data["description"],
        "an alias reads as what it names"
    );
    assert_eq!(
        data["properties"][4]["value"],
        json!({ "b": [1, "two"], "a": null })
    );
    assert_eq!(data["links"][1]["kind"], "other");
    assert_eq!(data["links"][1]["target"], format!("gone {EVIL}.yml"));

    let source = page.shown["opened"]["#catalog/s.md"]["text"]
        .as_str()
        .unwrap();
    for at in ["S", "H", "T"] {
        assert!(source.contains(&format!("{at} {EVIL}")), "{source}");
    }
    let broken = page.shown["opened"]["#concept/broken"].to_string();
    assert!(
        broken.contains("does not parse") && broken.contains("onerror=alert(1)"),
        "{broken}"
    );
    assert!(page.shown["results"]["text"]
        .as_str()
        .unwrap()
        .contains(EVIL));

    let made = strings(&page.shown["made"]);
    assert!(!made.is_empty() && !made.contains(&"script") && !made.contains(&"img"));
    for href in strings(&page.shown["hrefs"]) {
        assert!(
            ["#", "http://", "https://"]
                .iter()
                .any(|p| href.starts_with(p)),
            "a link leads to {href}"
        );
    }
}

/// A relative link in prose opens the entry it names. It was shown as raw Markdown, so a corpus
/// that cites its sources beside its sentences read as a page of paths.
#[test]
fn a_relative_link_in_prose_opens_its_entry() {
    let source = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let path = source.path().join(".yidam").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("config.toml", "");
    for class in ["sign", "site"] {
        write(
            &format!("corpus/{class}.ont.yml"),
            &format!("class: {class}\nlabel: {class}\n"),
        );
    }
    let node = |class: &str, name: &str, description: &str| {
        write(
            &format!("corpus/{class}/{name}.yml"),
            &format!(
                "class: {class}\nlabel: {name}\ndescription: |\n  {}\nlinks:\n  \
                 - target: ../{class}.ont.yml\n    relationship: instance-of\n",
                description.replace('\n', "\n  ")
            ),
        );
    };
    node(
        "sign",
        "one",
        "Cited. [verified] [A source](../../catalog/a.md) and **[in bold](two.yml)**.\n\n\
         - [`other` class](../site/here.yml#L3-L4)\n\
         - [titled](<../../catalog/a.md> \"A title\")\n\
         - [from the root](../../../.yidam/catalog/a.md)\n\
         - [verified](two.yml)\n\n\
         Off the page: [a class](../site.ont.yml), [a program](../../computed/x.yml), \
         [gone](../../catalog/gone.md), [a heading](#part), [rooted](/catalog/a.md), \
         [outside](../../../../../.yidam/catalog/a.md), ![a picture](p.png).\n\n\
         [The web](https://example.org/a), [mail](mailto:a@example.org), \
         `[in code](two.yml)` and it is [open].",
    );
    node("sign", "two", "Plain.");
    node("site", "here", "Plain.");
    write(
        "catalog/a.md",
        "---\nname: A\n---\n[Its sign](../corpus/sign/one.yml), [beside it](b.md)\n",
    );
    write("catalog/b.md", "---\nname: B\n---\nPlain.\n");
    let page = open(source.path(), json!({ "query": "cited" }));

    let one = &page.shown["opened"]["#sign/one"];
    assert_eq!(
        one["said"],
        json!([
            ["A source", "#catalog/a.md"],
            ["in bold", "#sign/two"],
            ["other class", "#site/here"],
            ["titled", "#catalog/a.md"],
            ["from the root", "#catalog/a.md"],
            ["verified", "#sign/two"],
            ["The web", "https://example.org/a"],
        ])
    );
    let text = one["text"].as_str().unwrap();
    for shown in [
        "Cited. [verified] A source and in bold.",
        "Off the page: a class, a program, gone, a heading, rooted, outside, a picture.",
        "The web, [mail](mailto:a@example.org), [in code](two.yml) and it is [open].",
    ] {
        assert!(text.contains(shown), "{shown:?} is not in {text}");
    }
    assert_eq!(
        one["claims"], 2,
        "a claim tag beside a link is still marked"
    );
    // A link in a source is read from the catalog, not from the corpus.
    assert_eq!(
        page.shown["opened"]["#catalog/a.md"]["said"],
        json!([["Its sign", "#sign/one"], ["beside it", "#catalog/b.md"]])
    );

    // A result card is itself a link, so it holds none, even inside bold text.
    let results = &page.shown["results"];
    assert_eq!(results["anchors"], 1);
    let card = results["text"].as_str().unwrap();
    assert!(
        card.contains("Cited. [verified] A source and in bold."),
        "{card}"
    );
}

#[test]
fn a_node_has_an_address_and_a_missing_one_says_so() {
    let page = boot(
        "streamflow",
        json!({ "hash": "#concept/base-flow-separation", "query": "hydropeaking" }),
    );
    let shown = &page.shown;
    let arrived = &shown["opening"]["panel"];
    assert_eq!(arrived["open"], true, "the address opened nothing");
    let text = arrived["text"].as_str().unwrap();
    assert!(
        text.contains("no unique physically correct separation"),
        "{text}"
    );
    assert_eq!(
        arrived["claims"], 3,
        "each claim tag is marked beside its sentence"
    );

    assert_eq!(shown["missing"]["open"], true);
    let missing = shown["missing"]["text"].as_str().unwrap();
    assert!(
        missing.contains("no-such / node") || missing.contains("no-such/node"),
        "{missing}"
    );
    assert!(missing.contains("Not in this corpus"), "{missing}");
    assert_eq!(shown["closed"], json!({ "open": false, "hash": "" }));

    assert_eq!(
        strings(&shown["results"]["links"])[0],
        "#concept/hydropeaking"
    );
    assert!(!shown["results"]["text"].as_str().unwrap().contains('|'));
    assert_eq!(shown["results"]["browseHidden"], true);
}

/// A corpus with a vector index used to import two libraries and a model as it opened.
#[test]
fn an_index_is_offered_and_loads_nothing_until_it_is_asked_for() {
    let page = boot(
        "streamflow",
        json!({ "indexed": true, "near": "reach/tailwater" }),
    );
    let shown = &page.shown;
    assert_eq!(shown["before"], json!({ "fetched": [], "imported": [] }));
    let semantic = &shown["semantic"];
    assert_eq!(semantic["offered"], true);
    let note = semantic["note"].as_str().unwrap();
    assert!(
        note.contains("test/model") && note.contains("huggingface.co"),
        "the offer does not say what it downloads: {note}"
    );
    assert_eq!(
        semantic["after"],
        json!({ "fetched": ["bundle.yiz"], "imported": ["arrow", "transformers"] })
    );
    assert_eq!(strings(&semantic["results"]), ["#reach/tailwater"]);
}

/// The opening of chat's system prompt, on both of its routes.
const ASKED: &str = "You answer questions about a specific knowledge corpus. Ground every answer in \
                     the provided corpus nodes; if they do not contain the answer, say so plainly.\n\n";

/// Chat's prompt over an index is a baseline another measurement compares against (#2638), so it
/// is held word for word: the index's own rows, whether or not search by meaning was turned on
/// first.
#[test]
fn chat_over_an_index_is_grounded_in_its_rows() {
    let page = boot(
        "streamflow",
        json!({ "indexed": true, "skip_semantic": true, "near": "reach/tailwater", "ask": "why?" }),
    );
    let chat = &page.shown["chat"];
    assert_eq!(
        chat["prompt"],
        json!([
            { "role": "system", "content": format!("{ASKED}Corpus nodes:\n- near: t") },
            { "role": "user", "content": "why?" },
        ])
    );
    assert!(chat["consent"].as_str().unwrap().contains("test/model"));
    assert!(!chat["text"].as_str().unwrap().contains("did not load"));
}

/// Without an index the model was handed no nodes at all, and answered that the corpus was empty.
/// None of the published examples has one.
#[test]
fn chat_without_an_index_is_grounded_in_the_nodes_the_page_holds() {
    for (site, ask) in [
        (json!({}), "What is this corpus about?"),
        (json!({}), "Who are the Marburys?"),
        (
            json!({ "indexed": true, "offline": true }),
            "Who are the Marburys?",
        ),
    ] {
        let mut site = site;
        site["ask"] = json!(ask);
        let page = boot("genealogy", site.clone());
        let chat = &page.shown["chat"];
        let prompt = chat["prompt"][0]["content"].as_str().unwrap();
        assert_eq!(chat["prompt"][1]["content"], ask);
        assert!(prompt.starts_with(ASKED), "{prompt}");
        assert!(
            prompt.contains(
                "is titled \"a page to read\" and holds 9 nodes: 3 event, 3 person, 3 record. What"
            ),
            "{prompt}"
        );
        let text = chat["text"].as_str().unwrap();
        for node in page.data["nodes"].as_array().unwrap() {
            let description = node["description"].as_str().unwrap().trim();
            assert!(
                prompt.contains(description),
                "{} is not in {prompt}",
                node["id"]
            );
            // Every node the answer could draw on is named under it.
            assert!(text.contains(node["label"].as_str().unwrap()), "{text}");
        }
        assert!(
            prompt.contains("date: 1873-06-11"),
            "no properties: {prompt}"
        );
        assert_eq!(
            text.contains("index did not load"),
            site["offline"] == true,
            "{site}"
        );
        let imported = strings(&chat["imported"]);
        assert_eq!(imported, ["webllm"], "{site}");
    }
}

/// A corpus larger than the model can read is cut to what fits, the best matches first. A search
/// finds the same node by the same words.
#[test]
fn chat_over_a_large_corpus_is_given_the_nodes_that_match() {
    let source = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let path = source.path().join(".yidam").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("config.toml", "");
    write("corpus/note.ont.yml", "class: note\nlabel: Note\n");
    let node = |name: &str, label: &str, description: &str| {
        write(
            &format!("corpus/note/{name}.yml"),
            &format!("class: note\nlabel: {label}\ndescription: {description}\n"),
        );
    };
    for n in 0..60 {
        node(
            &format!("n{n:02}"),
            &format!("Filler {n:02}"),
            &"padding ".repeat(60),
        );
    }
    node("zz", "Zebra", "The one that was asked for.");
    // Longer than the whole allowance, in letters of three bytes each.
    node("zzz", "Okapi", &"\u{3042}".repeat(5000));

    let page = open(
        source.path(),
        json!({ "query": "zebras?", "ask": "Any Zebra's?" }),
    );
    assert_eq!(strings(&page.shown["results"]["links"]), ["#note/zz"]);
    let prompt = page.shown["chat"]["prompt"][0]["content"].as_str().unwrap();
    let (_, nodes) = prompt.split_once("Corpus nodes:\n").unwrap();
    assert!(
        nodes.starts_with("- Zebra (note): The one that was asked for.\n"),
        "{nodes}"
    );
    assert!(nodes.len() < 8200 && nodes.contains("Filler 00"), "{nodes}");
    assert!(!nodes.contains("Okapi"), "{nodes}");
    let given = nodes.lines().filter(|l| l.starts_with("- ")).count();
    assert!(
        prompt.contains(&format!(
            "holds 62 nodes: 62 note. {given} of them are below."
        )),
        "{prompt}"
    );

    // The best match is cut rather than left out, and never through a letter.
    let page = open(source.path(), json!({ "ask": "okapi" }));
    let prompt = page.shown["chat"]["prompt"][0]["content"].as_str().unwrap();
    let (_, nodes) = prompt.split_once("Corpus nodes:\n").unwrap();
    assert!(nodes.starts_with("- Okapi (note): \u{3042}"), "{nodes}");
    assert!((7000..=8000).contains(&nodes.len()), "{}", nodes.len());
    assert!(!nodes.contains('\u{fffd}'), "{nodes}");
}
