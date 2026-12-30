use anyhow::Result;
use serde_json::json;

use super::bundle::render_bundle;
use crate::model::DomainModel;

/// The version of `web.config.json`. `main.js` is written beside it by the same export, so nothing
/// compares it yet.
const WEB_CONFIG_VERSION: &str = "1";

/// Default WebLLM model: broad WebGPU support at a tolerable download size.
const DEFAULT_WEBLLM_MODEL: &str = "Llama-3.2-1B-Instruct-q4f16_1-MLC";
/// Fallback for weak GPUs, attempted automatically when the default fails.
const FALLBACK_WEBLLM_MODEL: &str = "Qwen2.5-0.5B-Instruct-q4f16_1-MLC";

const INDEX_HTML: &str = include_str!("../../assets/web/index.html");
const MAIN_JS: &str = include_str!("../../assets/web/main.js");
const MAIN_CSS: &str = include_str!("../../assets/web/main.css");
/// The design system, concatenated by `build.rs` from the imports in `tokens.css`.
///
/// Emitted ahead of `MAIN_CSS`, which defines no tokens of its own. An exported page is
/// opened over `file://` and cannot fetch anything, so the system travels with it — which
/// is the constraint that produced a hand-copied subset before #465, and ten drifted values
/// with it.
const DESIGN_TOKENS: &str = include_str!(concat!(env!("OUT_DIR"), "/design-tokens.css"));
/// The design system's vendored fonts and their OFL licences, as `(path, bytes)` with the
/// path relative to `yidam/design/tokens/`, listed by `build.rs` from the directory.
///
/// `tokens/fonts.css` names each file by a relative `url()`, and the bundle carrying it is
/// written as `assets/main.css`, so these are written under `assets/` at the same paths
/// (#1680). Without them the page would render in the fallback faces, silently.
const DESIGN_FONTS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/design-fonts.rs"));
/// What is written at each node's public address, `node/<class>/<name>/`.
const NODE_HTML: &str = include_str!("../../assets/web/node.html");

/// Render the static web agent site: relative paths and their contents.
///
/// Pure transform of `model` and `data`, the corpus as [`super::export_web_data::page_data`]
/// reads it; the caller writes the files under the output directory. `uncommitted` is
/// [`render_bundle`]'s, for the bundle the site carries. Layout:
///
/// ```text
/// index.html            entry point (web.config.json and the corpus inlined for file:// use)
/// web.config.json       { bundle_path, domain, embed_config, webllm, cdn }
/// bundle.yiz            the same bytes `export --format bundle` produces
/// assets/main.js        retrieval + UI logic (vanilla, no module: see index.html)
/// assets/main.css       the design system, then the page's own styles
/// assets/fonts/…        the four font families as woff2, each with its LICENSE
/// node/<class>/<name>/  index.html, which opens the page at that node
/// ```
///
/// The last is what makes a locator resolve (#2566). [`node_locator`] names a node by a path,
/// and a static host has a file for a path or it answers 404. So a site published at a corpus's
/// `public_base` serves every address `serve --profile openai` cites and `export --format rdf`
/// names a subject by, and serves none for a node it does not hold.
///
/// transformers.js, apache-arrow, and WebLLM are loaded from the CDN URLs
/// pinned in the config — the exporter ships no model weights. Model IDs are
/// configuration, never hardcoded in the JS.
pub(crate) fn render_web(
    model: &DomainModel,
    data: &serde_json::Value,
    webllm_model: Option<&str>,
    uncommitted: bool,
) -> Result<Vec<(String, Vec<u8>)>> {
    let embed_config = model
        .index
        .as_ref()
        .and_then(|idx| idx.embed_config.as_ref())
        .map(serde_json::to_value)
        .transpose()?
        .unwrap_or(serde_json::Value::Null);

    let config = json!({
        "format_version": WEB_CONFIG_VERSION,
        "bundle_path": "bundle.yiz",
        "domain": model.provenance.domain,
        "commit": model.provenance.commit,
        "genesis": model.provenance.genesis,
        "embed_config": embed_config,
        "webllm": {
            "model": webllm_model.unwrap_or(DEFAULT_WEBLLM_MODEL),
            "fallback_model": FALLBACK_WEBLLM_MODEL,
        },
        "cdn": {
            "transformers": "https://cdn.jsdelivr.net/npm/@huggingface/transformers@3.4.2/+esm",
            "arrow": "https://cdn.jsdelivr.net/npm/apache-arrow@17.0.0/+esm",
            "webllm": "https://cdn.jsdelivr.net/npm/@mlc-ai/web-llm@0.2.79/+esm",
        },
    });
    let config_json = serde_json::to_string_pretty(&config)?;

    // The corpus goes in first and the config second, each once: the config's place comes
    // earlier in the page, so a node that writes either placeholder is left as it wrote it.
    let index_html = INDEX_HTML
        .replacen(
            "__CORPUS_JSON__",
            &inline_json(&serde_json::to_string(data)?),
            1,
        )
        .replacen("__WEB_CONFIG_JSON__", &inline_json(&config_json), 1);
    let bundle = render_bundle(model, uncommitted)?;

    let mut files = vec![
        ("index.html".to_string(), index_html.into_bytes()),
        ("web.config.json".to_string(), config_json.into_bytes()),
        ("bundle.yiz".to_string(), bundle),
        ("assets/main.js".to_string(), MAIN_JS.as_bytes().to_vec()),
        // Tokens first, component styles after — the order the cascade needs, and the
        // order the imports in `tokens.css` give within the bundle itself. One file rather than
        // two, because a second `<link>` is a second thing an offline page can fail to find.
        (
            "assets/main.css".to_string(),
            format!("{DESIGN_TOKENS}\n{MAIN_CSS}").into_bytes(),
        ),
    ];
    files.extend(
        DESIGN_FONTS
            .iter()
            .map(|(rel, bytes)| (format!("assets/{rel}"), bytes.to_vec())),
    );
    for node in data["nodes"].as_array().into_iter().flatten() {
        let id = node["id"].as_str().unwrap_or_default();
        let locator = node_locator("", id);
        let path = locator.trim_start_matches('/');
        let title = match node["label"].as_str() {
            Some(label) if !label.is_empty() => label,
            _ => id,
        };
        let target = json!({ "id": id, "depth": path.split('/').count() });
        let html = NODE_HTML
            .replacen("__NODE_JSON__", &inline_json(&target.to_string()), 1)
            .replacen("__NODE_TITLE__", &escape_text(title), 1);
        files.push((format!("{path}/index.html"), html.into_bytes()));
    }
    Ok(files)
}

/// The locator of this corpus's own node `id` under `base`: `<base>/node/<class>/<name>`.
///
/// Built from the id and not by parsing one. `skill/x` parses as a skill, and in a corpus with a
/// class named `skill` it is a node's id. The one renderer still writes the string.
pub(crate) fn node_locator(base: &str, id: &str) -> String {
    yidam_core::uri::render_locator(
        base,
        &yidam_core::uri::Reference {
            corpus: None,
            kind: yidam_core::uri::Kind::Node,
            path: id.to_string(),
            rev: None,
            fragment: None,
        },
    )
}

/// `text` as the text of an HTML element.
fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

/// `json` as it may be written inside a `<script>` element.
///
/// A browser ends the element at the first `</script`, wherever it falls, and corpus text may
/// hold one. JSON has `<` only inside its strings, where the escape means the same character.
fn inline_json(json: &str) -> String {
    json.replace('<', "\\u003c")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed_config::EmbedConfig;
    use crate::model::{IndexData, RenderedViews};

    fn model(index: Option<IndexData>) -> DomainModel {
        DomainModel {
            classes: vec![],
            instances: vec![],
            skills: vec![],
            decisions: vec![],
            roles: Vec::new(),
            index,
            provenance: crate::model::test_provenance(),
            rendered: RenderedViews {
                corpus_index: String::new(),
                graph_check: String::new(),
                decisions_log: String::new(),
                skills_index: String::new(),
            },
        }
    }

    fn indexed_model() -> DomainModel {
        model(Some(IndexData {
            arrow_ipc: b"stub".to_vec(),
            tonpa_ipc: None,
            meta_raw: b"{}".to_vec(),
            meta: serde_json::json!({}),
            source: crate::index_source::IndexSource::Local,
            dir: std::path::PathBuf::new(),
            embed_config: Some(EmbedConfig::for_fastembed_model(
                "Xenova/all-MiniLM-L6-v2",
                384,
                "onnx/model_quantized.onnx",
                "AllMiniLML6V2Q",
            )),
        }))
    }

    fn no_corpus() -> serde_json::Value {
        serde_json::json!({ "nodes": [], "sources": [] })
    }

    /// The JSON the page reads back out of the `<script>` element called `id`, found the way a
    /// browser finds it: up to the first `</script`.
    fn inlined(html: &str, id: &str) -> serde_json::Value {
        let open = format!("id=\"{id}\">");
        let rest = &html[html.find(&open).unwrap() + open.len()..];
        serde_json::from_str(&rest[..rest.to_lowercase().find("</script").unwrap()]).unwrap()
    }

    /// Corpus text cannot end the element that holds it, open another, or pass for the
    /// exporter's own placeholder (#2659).
    #[test]
    fn hostile_corpus_text_stays_inside_the_data() {
        let hostile = "</script><img src=x onerror=alert(1)><!-- <script> __WEB_CONFIG_JSON__";
        let data = serde_json::json!({ "nodes": [{ "label": hostile }], "sources": [] });
        let mut m = indexed_model();
        m.provenance.domain = format!("{hostile} __CORPUS_JSON__");
        let files = render_web(&m, &data, None, false).unwrap();
        let html = std::str::from_utf8(file(&files, "index.html")).unwrap();
        assert_eq!(inlined(html, "corpus-data"), data);
        assert_eq!(inlined(html, "web-config")["domain"], m.provenance.domain);
        assert!(
            !html.contains("<img"),
            "corpus text reached the page as markup"
        );
        assert_eq!(
            html.matches("<script").count(),
            INDEX_HTML.matches("<script").count()
        );
    }

    fn file<'a>(files: &'a [(String, Vec<u8>)], name: &str) -> &'a [u8] {
        &files
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("missing {name}"))
            .1
    }

    #[test]
    fn renders_the_five_page_files_then_the_fonts() {
        let files = render_web(&indexed_model(), &no_corpus(), None, false).unwrap();
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names[..5],
            [
                "index.html",
                "web.config.json",
                "bundle.yiz",
                "assets/main.js",
                "assets/main.css"
            ]
        );
        let fonts = &names[5..];
        assert!(
            fonts.iter().all(|n| n.starts_with("assets/fonts/")),
            "only fonts follow the page's own files: {fonts:?}"
        );
        assert_eq!(fonts.iter().filter(|n| n.ends_with(".woff2")).count(), 44);
        assert_eq!(fonts.iter().filter(|n| n.ends_with("/LICENSE")).count(), 4);
    }

    /// Every `url()` the stylesheet names is a file the export writes, and every brand
    /// family has a face (#1680).
    ///
    /// `tokens/fonts.css` names its woff2 files by relative path, and the page resolves them
    /// against `assets/`. A name that is not written fails without a sound: the browser
    /// falls back to Georgia or the system sans, and the page still looks finished. So each
    /// target is looked up among the written files and checked to be a woff2.
    ///
    /// The families are read from `typography.css`'s stacks rather than listed here: the
    /// first family of each `--font-*` stack is the brand face, and it needs a rule.
    #[test]
    fn every_font_the_stylesheet_names_is_written_beside_it() {
        let files = render_web(&indexed_model(), &no_corpus(), None, false).unwrap();
        let css = std::str::from_utf8(file(&files, "assets/main.css")).unwrap();
        let mut rules = String::new();
        let mut rest = css;
        while let Some(open) = rest.find("/*") {
            rules.push_str(&rest[..open]);
            rest = rest[open + 2..]
                .split_once("*/")
                .map_or("", |(_, after)| after);
        }
        rules.push_str(rest);

        let mut named = 0;
        for (at, _) in rules.match_indices("url(") {
            let target = rules[at + 4..]
                .trim_start_matches([' ', '\'', '"'])
                .split(['\'', '"', ')'])
                .next()
                .unwrap();
            let bytes = file(&files, &format!("assets/{target}"));
            assert!(
                bytes.starts_with(b"wOF2"),
                "assets/{target} is written but is not a woff2 file"
            );
            named += 1;
        }
        assert_eq!(
            named, 44,
            "the stylesheet names {named} font file(s), not 44"
        );

        let typography = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/design/tokens/typography.css"
        ))
        .unwrap();
        let mut families = 0;
        for line in typography.lines() {
            let Some(stack) = line.trim().strip_prefix("--font-") else {
                continue;
            };
            let Some((_, value)) = stack.split_once(':') else {
                continue;
            };
            let family = value
                .trim()
                .split(',')
                .next()
                .unwrap()
                .trim_matches(['\'', '"', ' ']);
            assert!(
                rules.contains(&format!("font-family: '{family}';")),
                "typography.css puts `{family}` first in a stack and assets/main.css has no \
                 @font-face for it, so the page renders it in a fallback face"
            );
            families += 1;
        }
        assert_eq!(
            families, 4,
            "typography.css declares {families} font stack(s), not 4"
        );
    }

    #[test]
    fn config_carries_embed_contract_and_models() {
        let files = render_web(&indexed_model(), &no_corpus(), None, false).unwrap();
        let config: serde_json::Value =
            serde_json::from_slice(file(&files, "web.config.json")).unwrap();
        assert_eq!(config["bundle_path"], "bundle.yiz");
        assert_eq!(config["domain"], "test-domain");
        assert_eq!(
            config["embed_config"]["model_id"],
            "Xenova/all-MiniLM-L6-v2"
        );
        assert_eq!(
            config["embed_config"]["model_file"],
            "onnx/model_quantized.onnx"
        );
        assert_eq!(config["webllm"]["model"], DEFAULT_WEBLLM_MODEL);
        assert_eq!(config["webllm"]["fallback_model"], FALLBACK_WEBLLM_MODEL);
        assert!(config["cdn"]["transformers"]
            .as_str()
            .unwrap()
            .starts_with("https://"));
    }

    #[test]
    fn webllm_model_is_configurable() {
        let files = render_web(
            &indexed_model(),
            &no_corpus(),
            Some("Phi-3.5-mini-instruct-q4f16_1-MLC"),
            false,
        )
        .unwrap();
        let config: serde_json::Value =
            serde_json::from_slice(file(&files, "web.config.json")).unwrap();
        assert_eq!(
            config["webllm"]["model"],
            "Phi-3.5-mini-instruct-q4f16_1-MLC"
        );
    }

    #[test]
    fn index_html_inlines_the_config() {
        let files = render_web(&indexed_model(), &no_corpus(), None, false).unwrap();
        let html = std::str::from_utf8(file(&files, "index.html")).unwrap();
        assert!(
            !html.contains("__WEB_CONFIG_JSON__"),
            "placeholder replaced"
        );
        assert_eq!(inlined(html, "corpus-data"), no_corpus());
        assert!(html.contains("\"model_id\": \"Xenova/all-MiniLM-L6-v2\""));
        assert!(html.contains("assets/main.js"));
    }

    #[test]
    fn embed_config_is_null_without_index() {
        let files = render_web(&model(None), &no_corpus(), None, false).unwrap();
        let config: serde_json::Value =
            serde_json::from_slice(file(&files, "web.config.json")).unwrap();
        assert!(config["embed_config"].is_null());
    }

    /// The stylesheet asks the network for nothing (#1680).
    ///
    /// `yidam/design/tokens/fonts.css` was an `@import` from Google Fonts, and the design
    /// bundle used to carry it into every exported page as its first rule: a request to a
    /// third party, made on open, that no config names and no consent covers — from a page
    /// whose one stylesheet is one file so that it works offline. The fonts are vendored now
    /// and `build.rs` drops any `@import`; this is the half that reads what a reader's
    /// browser is actually handed.
    ///
    /// Comments are skipped, since the design files name `@import` in prose. The tokens are
    /// asserted present first, because an empty stylesheet imports nothing either.
    #[test]
    fn the_stylesheet_requests_nothing_over_the_network() {
        let files = render_web(&indexed_model(), &no_corpus(), None, false).unwrap();
        let css = std::str::from_utf8(file(&files, "assets/main.css")).unwrap();
        assert!(
            css.contains("--font-serif:") && css.contains("--ink-900:"),
            "the exported stylesheet carries no design tokens, so there is nothing to check"
        );

        let mut rules = String::new();
        let mut rest = css;
        while let Some(open) = rest.find("/*") {
            rules.push_str(&rest[..open]);
            rest = rest[open + 2..]
                .split_once("*/")
                .map_or("", |(_, after)| after);
        }
        rules.push_str(rest);

        assert!(
            !rules.contains("@import"),
            "assets/main.css has an @import. A relative one resolves to a file the export \
             never writes; a remote one is a request the reader was not asked about."
        );
        for scheme in ["http://", "https://", "url(//", "url('//", "url(\"//"] {
            assert!(
                !rules.contains(scheme),
                "assets/main.css names a remote resource (`{scheme}`), and the page is opened \
                 over file://. Network access belongs in web.config.json's `cdn`, behind the \
                 reader's consent."
            );
        }
    }

    #[test]
    fn bundle_matches_render_bundle_output() {
        let m = indexed_model();
        let files = render_web(&m, &no_corpus(), None, false).unwrap();
        assert_eq!(
            file(&files, "bundle.yiz"),
            render_bundle(&m, false).unwrap().as_slice()
        );
    }
}
