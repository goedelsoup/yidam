use anyhow::Result;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::bundle::{render_bundle, warn_if_uncommitted};
use super::export_graphml::render_graphml;
use super::export_llms::{render_llms, LlmsPack};
#[cfg(feature = "export-graph")]
use super::export_rdf::{render_rdf_jsonld, render_rdf_turtle};
#[cfg(feature = "export-sqlite")]
use super::export_sqlite::render_sqlite;
use super::export_web::render_web;
use crate::model::{load_domain_model, DomainModel};
use crate::newer::{explain, PinAt};

/// RDF serialization selected by `--rdf-format`; omitted → both are written.
#[derive(Debug, Clone, clap::ValueEnum)]
pub enum RdfFormat {
    Turtle,
    Jsonld,
}

/// Format-specific options for [`export`].
#[derive(Default)]
pub struct ExportOptions {
    /// WebLLM model id pinned into `web.config.json` (web format only).
    pub webllm_model: Option<String>,
    /// RDF serialization (rdf format only); `None` writes both.
    pub rdf_format: Option<RdfFormat>,
    /// Approximate token budget for the llms format; `None` emits everything.
    pub token_budget: Option<usize>,
    /// Overwrite generated files that were edited since the last export (warehouse, textql).
    pub force: bool,
    /// Where the textql folder sits in its repository; `None` is the output folder's name.
    pub prefix: Option<String>,
    /// Write a breaking contract change for review instead of refusing it (warehouse).
    pub allow_breaking: bool,
    /// Add the `corpus` feed: the nodes as NDJSON rows and their load scripts (warehouse).
    pub with_corpus: bool,
    /// The SQL dialect the warehouse format writes (RFC-0074).
    pub dialect: crate::warehouse::Dialect,
}

/// Available export formats.
///
/// Use `yidam export --list` to see the full list with default output paths.
#[derive(Debug, Clone, clap::ValueEnum)]
pub enum ExportFormat {
    Bundle,
    Web,
    Rdf,
    #[value(name = "graphml")]
    GraphMl,
    Sqlite,
    Llms,
    /// RFC-0049: the ontology as a warehouse contract (DDL and `contract.json`), in
    /// BigQuery's dialect or, with `--dialect duckdb`, DuckDB's (RFC-0074).
    Warehouse,
    /// RFC-0049: Markdown and CSV for TextQL's git-synced Ontology folder.
    Textql,
}

impl ExportFormat {
    /// Where the format writes when `--out` is absent; `None` is stdout.
    ///
    /// `llms` is the one that answers `None`. It is the export an agent runs to *read* a
    /// corpus, and a default of `llms.txt` at the root left every such read with an untracked
    /// file in the tree it had only meant to inspect (#919). The others are artefacts: a
    /// bundle, a site, a database. Nobody pipes those, so they keep a place on disk.
    fn default_output(&self, root: &Path) -> Option<PathBuf> {
        Some(match self {
            Self::Bundle => root.join(".yidam").join("bundle.yiz"),
            Self::Web => root.join(".yidam").join("web"),
            Self::Rdf => root.join("corpus.ttl"),
            Self::GraphMl => root.join("corpus.graphml"),
            Self::Sqlite => root.join("corpus.db"),
            Self::Llms => return None,
            Self::Warehouse => root.join("warehouse"),
            Self::Textql => root.join("textql"),
        })
    }

    /// The directories an export in this format is built from (#2541).
    ///
    /// No wildcard arm, so a format added here says what it reads before it compiles. A
    /// directory and not a file in every arm, as `vault::derived_sources` has it: `textql` reads
    /// the class files and no node, and a private directory beside them still refuses it.
    fn sources(&self) -> Vec<&'static str> {
        use crate::vault::{derived_sources, Derived};
        match self {
            // The site carries the bundle.
            Self::Bundle | Self::Web => derived_sources(Derived::Bundle).to_vec(),
            // `public_base` is written into every subject.
            Self::Rdf => vec![".yidam/corpus", ".yidam/config.toml"],
            Self::GraphMl | Self::Llms => vec![".yidam/corpus"],
            // The index's rows, text included, become a table.
            Self::Sqlite => derived_sources(Derived::Index).to_vec(),
            // A feed names the catalog entry it loads.
            Self::Warehouse | Self::Textql => {
                vec![".yidam/corpus", ".yidam/catalog", ".yidam/warehouse"]
            }
        }
    }

    /// Refuse this export if a declared private path is part of what it is built from.
    ///
    /// Here and not in [`export`], so that it is asked before the model is read, and so that
    /// `yidam bundle` asks it too.
    pub(super) fn clear(&self, root: &Path) -> Result<()> {
        use clap::ValueEnum as _;
        let name = self
            .to_possible_value()
            .map(|v| v.get_name().to_string())
            .unwrap_or_default();
        // The vault's word for a bundle, which a local policy may already test for.
        let kind = match self {
            Self::Bundle => name,
            _ => format!("{name} export"),
        };
        crate::publish::clear(root, &format!("write the {kind}"), &kind, &self.sources())
    }
}

/// Print available export formats and their current implementation status.
pub fn list_formats() {
    // Formats behind optional features report their status for *this* build so
    // `--list` never claims a capability the binary was not compiled with.
    let rdf = if cfg!(feature = "export-graph") {
        "✓ implemented"
    } else {
        "  needs --features export-graph"
    };
    let sqlite = if cfg!(feature = "export-sqlite") {
        "✓ implemented"
    } else {
        "  needs --features export-sqlite"
    };
    let mcp = if cfg!(feature = "vector-read") {
        "  run `yidam serve --mcp`"
    } else {
        "  needs --features vector-read"
    };
    let formats: &[(&str, &str)] = &[
        ("bundle", "✓ implemented"),
        ("web", "✓ implemented"),
        ("mcp", mcp),
        ("rdf", rdf),
        ("graphml", "✓ implemented"),
        ("sqlite", sqlite),
        ("llms", "✓ implemented"),
        ("warehouse", "✓ implemented"),
        ("textql", "✓ implemented"),
    ];
    for (name, status) in formats {
        println!("{name:<10} {status}");
    }
}

/// Export `model` in `format` and write the result to `out`.
///
/// This function is a pure dispatcher: it calls the format-specific renderer
/// (which takes `&DomainModel` and returns bytes), then writes to disk.
/// To add a new format: add a variant to [`ExportFormat`], add a `render_<format>`
/// function in its own module, and add an arm here.
/// `root` is the corpus `model` was loaded from. It is a parameter rather than a thing this
/// looks up, because a renderer that reaches for [`crate::paths::repo_root`] on its own is a
/// *second* answer to "which corpus?" — and the two were free to differ the moment `--root`
/// existed. `llms` did exactly that (#421, #236).
pub fn export(
    model: &DomainModel,
    root: &Path,
    format: ExportFormat,
    out: &Path,
    options: &ExportOptions,
) -> Result<()> {
    match format {
        ExportFormat::Bundle => {
            let bytes = render_bundle(model, warn_if_uncommitted(root, model)?)?;
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(out, &bytes)?;
            let index_note = if model.index.is_some() {
                " + vector index"
            } else {
                ""
            };
            println!(
                "Bundle written: {} classes, {} instances, {} skills, {} decisions{index_note}, \
                 {} bytes → {}",
                model.classes.len(),
                model.instances.len(),
                model.skills.len(),
                model.decisions.len(),
                bytes.len(),
                out.display(),
            );
        }
        ExportFormat::Web => {
            let mut data = super::export_web_data::page_data(&crate::corpus::Corpus::open(root));
            // The page names the commit it was written from, and the files it was written from
            // may have moved past it. Outside a repository there is no commit to qualify.
            let read = [".yidam/corpus", ".yidam/catalog"].map(String::from);
            data["uncommitted"] = super::operational::dirty(root, &read)
                .is_ok_and(|changed| !changed.is_empty())
                .into();
            let files = render_web(
                model,
                &data,
                options.webllm_model.as_deref(),
                warn_if_uncommitted(root, model)?,
            )?;
            for (rel, bytes) in &files {
                let path = out.join(rel);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, bytes)?;
            }
            let retrieval_note = if model.index.is_some() {
                "semantic retrieval"
            } else {
                "keyword retrieval (no vector index — run `yidam index build` for semantic search)"
            };
            println!(
                "Web agent written: {} file(s) → {} ({retrieval_note})\n\
                 Open index.html, or serve the directory.",
                files.len(),
                out.display(),
            );
        }
        ExportFormat::Rdf => {
            #[cfg(not(feature = "export-graph"))]
            anyhow::bail!(
                "`rdf` export needs the `export-graph` feature — reinstall with \
                 `cargo install yidam --features export-graph`"
            );
            #[cfg(feature = "export-graph")]
            {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                // Read strictly: a config that fails to load would otherwise export under URNs
                // and read as a corpus that declared no base, changing every subject.
                let public_base = match crate::config::Config::at(root).strict()?.public_base {
                    Some(ref base) => Some(crate::public_base::normalise_base(base)?),
                    None => None,
                };
                let (turtle, jsonld) = match options.rdf_format {
                    Some(RdfFormat::Turtle) => (true, false),
                    Some(RdfFormat::Jsonld) => (false, true),
                    None => (true, true),
                };
                if turtle {
                    std::fs::write(out, render_rdf_turtle(model, public_base.as_deref())?)?;
                    println!("RDF (Turtle) written → {}", out.display());
                }
                if jsonld {
                    // With no explicit --rdf-format both are written: Turtle at
                    // `out`, JSON-LD beside it with the extension swapped.
                    let path = if turtle {
                        out.with_extension("jsonld")
                    } else {
                        out.to_path_buf()
                    };
                    std::fs::write(&path, render_rdf_jsonld(model, public_base.as_deref())?)?;
                    println!("RDF (JSON-LD) written → {}", path.display());
                }
            }
        }
        ExportFormat::GraphMl => {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(out, render_graphml(model)?)?;
            println!(
                "GraphML written: {} node(s) → {}",
                model.instances.len(),
                out.display()
            );
        }
        ExportFormat::Sqlite => {
            #[cfg(not(feature = "export-sqlite"))]
            anyhow::bail!(
                "`sqlite` export needs the `export-sqlite` feature — reinstall with \
                 `cargo install yidam --features export-sqlite`"
            );
            #[cfg(feature = "export-sqlite")]
            {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                render_sqlite(model, out)?;
            }
        }
        ExportFormat::Llms => {
            let pack = render_llms(model, root, options.token_budget);
            write_llms(
                &pack,
                options.token_budget,
                Some(out),
                &mut std::io::stdout(),
                &mut std::io::stderr(),
            )?;
        }
        ExportFormat::Warehouse => {
            let inputs = crate::warehouse::Inputs::load(root)?;
            let rendered = crate::warehouse::render_warehouse(
                model,
                &inputs,
                out,
                options.dialect,
                options.allow_breaking,
                options.with_corpus,
            )?;
            let done = crate::warehouse::ownership::write_owned(
                out,
                crate::warehouse::GENERATOR,
                crate::warehouse::MARKER_PREFIX,
                &rendered.files,
                Some(options.dialect.history()),
                options.force,
            )
            .map_err(|why| explain(why, &PinAt::Disk(root.to_path_buf())))?;
            println!(
                "Warehouse contract written → {}: {} written, {} unchanged, {} removed",
                out.display(),
                done.written.len(),
                done.unchanged.len(),
                done.removed.len(),
            );
            for rel in &done.left_alone {
                println!("  left alone: {rel} (not generated by yidam)");
            }
            match &rendered.migration {
                Some(rel) => {
                    println!("  migration: {rel}");
                    for change in &rendered.changes {
                        println!("    {change}");
                    }
                }
                None => println!("  migration: none, the contract is unchanged"),
            }
            if !rendered.breaking.is_empty() {
                println!(
                    "  breaking, written for review and not run: {}breaking/",
                    options.dialect.history()
                );
                for change in &rendered.breaking {
                    println!("    {change}");
                }
            }
            if rendered.feeds.is_empty() {
                println!(
                    "  feeds: none declared under {}",
                    crate::warehouse::FEEDS_DIR
                );
            } else {
                println!("  feeds: {}", rendered.feeds.join(", "));
                if !rendered.unmapped.is_empty() {
                    println!("  classes no feed maps: {}", rendered.unmapped.join(", "));
                }
            }
            if !rendered.other_dialect.is_empty() {
                println!(
                    "  feeds for another dialect, not rendered: {}",
                    rendered.other_dialect.join(", ")
                );
            }
            for line in &rendered.skipped {
                println!("  not exported: {line}");
            }
            if let Some(corpus) = &rendered.corpus {
                let total: usize = corpus.rows.iter().map(|(_, n)| n).sum();
                println!(
                    "  corpus: {total} rows across {} tables, loaded by feeds/corpus/load.sh",
                    corpus.rows.iter().filter(|(_, n)| *n > 0).count()
                );
                for line in &corpus.skipped {
                    println!("    not carried: {line}");
                }
            }
        }
        ExportFormat::Textql => {
            let inputs = crate::warehouse::Inputs::load(root)?;
            let prefix = options.prefix.clone().unwrap_or_else(|| {
                out.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "textql".into())
            });
            let folder = crate::warehouse::render_textql(model, &inputs, &prefix)?;
            let files: Vec<(String, Vec<u8>)> = folder
                .files
                .into_iter()
                .map(|(p, s)| (p, s.into_bytes()))
                .collect();
            let done = crate::warehouse::ownership::write_owned(
                out,
                crate::warehouse::textql::GENERATOR,
                crate::warehouse::textql::MARKER_PREFIX,
                &files,
                None,
                options.force,
            )
            .map_err(|why| explain(why, &PinAt::Disk(root.to_path_buf())))?;
            println!(
                "TextQL folder written → {}: {} written, {} unchanged, {} removed",
                out.display(),
                done.written.len(),
                done.unchanged.len(),
                done.removed.len(),
            );
            for rel in &done.left_alone {
                println!("  left alone: {rel} (not generated by yidam)");
            }
            for line in &folder.skipped {
                println!("  not exported: {line}");
            }
            println!(
                "  ANA.md is not written; it is loaded into every chat, so adding to it is the \
                 TextQL owner's call. The row to add:\n  {}",
                folder.navigation
            );
        }
    }
    Ok(())
}

/// Write an llms pack to `out`, or to `stdout` when `out` is `None`, and report what it holds.
///
/// The report goes where the pack does not. Written to a file, the pack leaves stdout free
/// and the report takes it. Written to stdout, the report moves to `stderr`, because a
/// summary line inside the pack would be pasted into a context window with it. There a failed
/// write of the report is dropped, because the pack is already out whole (#2984).
fn write_llms(
    pack: &LlmsPack,
    token_budget: Option<usize>,
    out: Option<&Path>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<()> {
    let dest = out.map_or_else(|| "stdout".to_string(), |p| p.display().to_string());
    let budget_note = match token_budget {
        Some(budget) => format!(" (token budget: {budget})"),
        None => String::new(),
    };
    // The count a reader needs is what the pack holds, not what the corpus holds — those
    // differ exactly when the budget bit, which is the case where being told the corpus size
    // is worst.
    let count = if pack.written == pack.total {
        format!("{} node(s)", pack.total)
    } else {
        format!("{} of {} node(s)", pack.written, pack.total)
    };
    let mut report = Vec::new();
    writeln!(
        report,
        "llms.txt written: {count}, ~{} tokens{budget_note} → {dest}",
        pack.text.len() / 4,
    )?;
    if pack.omitted() > 0 {
        let breakdown: Vec<String> = pack
            .omitted_by_class
            .iter()
            .map(|(class, n)| format!("{class}: {n}"))
            .collect();
        writeln!(
            report,
            "  omitted {} node(s) ({}) — see the trailing `# Omitted:` line",
            pack.omitted(),
            breakdown.join(", "),
        )?;
    }
    if pack.elided > 0 {
        writeln!(
            report,
            "  elided {} description(s) to fit; labels and links kept",
            pack.elided,
        )?;
    }
    match out {
        Some(path) => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, &pack.text)?;
            stdout.write_all(&report)?;
        }
        None => {
            stdout.write_all(pack.text.as_bytes())?;
            stdout.flush()?;
            let _ = stderr.write_all(&report);
        }
    }
    Ok(())
}

/// Load the domain model and export in `format`.
///
/// Resolves the output path from `out` or uses the format-specific default. A format whose
/// default is stdout (`llms`, see [`ExportFormat::default_output`]) prints there instead.
/// This is the command-level entry point; [`export`] is the pure dispatch layer.
pub fn run_export(
    root: Option<&Path>,
    format: ExportFormat,
    out: Option<&Path>,
    options: &ExportOptions,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    // A directory that is not a corpus produced a *successful* export of nothing: every
    // format, exit 0, an artefact written. `--format bundle` and `--format web` also created
    // the `.yidam/` directory on the way, so the run that should have been refused left behind
    // the one marker every gate keys on. `require_yidam_repo`'s doc draws the line this
    // crosses — a *report* may print that it found nothing, and a command that writes may not,
    // because the empty artefact then travels to whatever reads it.
    //
    // Before the model rather than after: an export refused for having no corpus should say so
    // by name, not report the emptiness that follows from it.
    crate::paths::require_yidam_repo(&root)?;
    format.clear(&root)?;
    // The two formats that write a bundle, which carries the base to whoever installs it.
    if matches!(format, ExportFormat::Bundle | ExportFormat::Web) {
        crate::public_base::warn_if_unusable(&root);
    }
    let model = load_domain_model(&root)?.local_index_only();
    let default_out = format.default_output(&root);
    match out.or(default_out.as_deref()) {
        Some(out_path) => export(&model, &root, format, out_path, options),
        None => {
            let pack = render_llms(&model, &root, options.token_budget);
            write_llms(
                &pack,
                options.token_budget,
                None,
                &mut std::io::stdout(),
                &mut std::io::stderr(),
            )
        }
    }
}

/// Unix seconds → ISO-8601 UTC.
///
/// The date half is [`crate::dates::civil_from_days`]; this adds the time of day and the
/// formatting. Shared by the llms (light) and rdf (gated) exporters, so it lives in the
/// base export module rather than either optional one.
pub(crate) fn unix_to_iso(secs: u64) -> String {
    let rem = secs % 86400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (year, month, d) = crate::dates::civil_from_days((secs / 86400) as i64);
    format!("{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// `yidam export`'s arguments (#1629).
///
/// `--format` is optional to clap only because `--list` stands in for it, so reading it is a
/// decision — [`ExportArgs::action`] — and not an `unwrap` in the binary.
#[derive(clap::Args, Debug)]
pub struct ExportArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Output format (use --list to see available formats and their status)
    #[arg(long, value_enum, required_unless_present = "list")]
    format: Option<ExportFormat>,
    /// Output path (default: format-specific, e.g. .yidam/bundle.yiz for bundle; stdout for llms)
    #[arg(long)]
    out: Option<PathBuf>,
    /// WebLLM model id for the web format's chat panel (default: Llama-3.2-1B-Instruct)
    #[arg(long, value_name = "MODEL_ID")]
    webllm_model: Option<String>,
    /// RDF serialization for the rdf format (default: both Turtle and JSON-LD)
    #[arg(long, value_enum, value_name = "FORMAT")]
    rdf_format: Option<RdfFormat>,
    /// Approximate token budget for the llms format (1 token ≈ 4 chars; default: unlimited)
    #[arg(long, value_name = "TOKENS")]
    token_budget: Option<usize>,
    /// Overwrite generated files edited since the last export (warehouse, textql).
    /// A file yidam did not generate is never touched.
    #[arg(long)]
    force: bool,
    /// Where the folder sits in the TextQL repository, for the navigation row the textql
    /// format prints (default: the output folder's name)
    #[arg(long, value_name = "DIR")]
    prefix: Option<String>,
    /// Write a breaking contract change (a removed or retyped column, a removed value) to
    /// ddl/<dialect>/breaking/ for review instead of refusing it (warehouse)
    #[arg(long)]
    allow_breaking: bool,
    /// Add the corpus's own nodes as the feed `corpus`: NDJSON rows, their load scripts and
    /// load.sh, under feeds/corpus/ (warehouse)
    #[arg(long)]
    with_corpus: bool,
    /// SQL dialect for the warehouse format: bigquery or duckdb (default: bigquery)
    #[arg(long, value_enum, value_name = "DIALECT")]
    dialect: Option<crate::warehouse::Dialect>,
    /// List available export formats and their implementation status
    #[arg(long)]
    list: bool,
}

/// What `yidam export`'s flags ask for.
#[derive(Debug)]
pub(crate) enum Action {
    /// `--list`: print the formats this build has.
    List,
    /// Export in this format.
    Write(ExportFormat),
}

impl ExportArgs {
    /// The action these flags select. `--list` wins over a `--format` beside it.
    ///
    /// Clap requires `--format` unless `--list` is present, so the refusal is for a caller
    /// that skipped clap; it is the sentence the `unwrap` it replaced never had.
    pub(crate) fn action(&self) -> Result<Action> {
        if self.list {
            return Ok(Action::List);
        }
        match &self.format {
            Some(format) => Ok(Action::Write(format.clone())),
            None => {
                anyhow::bail!("`yidam export` needs `--format`, or `--list` to see the formats")
            }
        }
    }

    /// Run `yidam export` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.action()? {
            Action::List => {
                list_formats();
                Ok(())
            }
            Action::Write(format) => {
                let options = ExportOptions {
                    webllm_model: self.webllm_model,
                    rdf_format: self.rdf_format,
                    token_budget: self.token_budget,
                    force: self.force,
                    prefix: self.prefix,
                    allow_breaking: self.allow_breaking,
                    with_corpus: self.with_corpus,
                    dialect: self.dialect.unwrap_or_default(),
                };
                run_export(self.root.as_deref(), format, self.out.as_deref(), &options)
            }
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{Action, ExportArgs, ExportFormat};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: ExportArgs,
    }

    fn parse(argv: &[&str]) -> ExportArgs {
        Harness::try_parse_from(std::iter::once("export").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn list_is_its_own_action() {
        assert!(matches!(parse(&["--list"]).action(), Ok(Action::List)));
    }

    #[test]
    fn list_wins_over_a_format_beside_it() {
        let args = parse(&["--list", "--format", "llms"]);
        assert!(matches!(args.action(), Ok(Action::List)));
    }

    #[test]
    fn a_format_is_written() {
        let args = parse(&["--format", "rdf"]);
        assert!(matches!(
            args.action(),
            Ok(Action::Write(ExportFormat::Rdf))
        ));
    }

    #[test]
    fn no_format_and_no_list_is_refused_by_name() {
        // Clap refuses this invocation before it gets here; set directly.
        let mut args = parse(&["--list"]);
        args.list = false;
        let err = args.action().unwrap_err();
        assert_eq!(
            err.to_string(),
            "`yidam export` needs `--format`, or `--list` to see the formats"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{unix_to_iso, write_llms, ExportFormat, LlmsPack};
    use std::collections::BTreeMap;
    use std::path::Path;

    fn pack(omitted: usize) -> LlmsPack {
        LlmsPack {
            text: "# Domain: d\n# Nodes: 2\n\n## concept/a\n".to_string(),
            total: 2 + omitted,
            written: 2,
            elided: 1,
            omitted_by_class: if omitted > 0 {
                BTreeMap::from([("concept".to_string(), omitted)])
            } else {
                BTreeMap::new()
            },
        }
    }

    /// #919: `llms` is the one format with nowhere on disk to go by default. Asserted over
    /// every variant, so a format added later has to pick a side here rather than inherit one.
    #[test]
    fn only_llms_defaults_to_stdout() {
        let root = Path::new("/corpus");
        for format in [
            ExportFormat::Bundle,
            ExportFormat::Web,
            ExportFormat::Rdf,
            ExportFormat::GraphMl,
            ExportFormat::Sqlite,
            ExportFormat::Llms,
        ] {
            let default = format.default_output(root);
            match format {
                ExportFormat::Llms => assert_eq!(default, None),
                _ => assert!(default.is_some_and(|p| p.starts_with(root)), "{format:?}"),
            }
        }
    }

    /// Stdout carries the pack and nothing else, byte for byte, so it can be piped or pasted.
    /// Every report line, the budget's included, is on stderr.
    #[test]
    fn to_stdout_the_pack_is_all_stdout_holds() {
        let p = pack(3);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        write_llms(&p, Some(100), None, &mut out, &mut err).unwrap();

        assert_eq!(String::from_utf8(out).unwrap(), p.text);
        let err = String::from_utf8(err).unwrap();
        assert!(
            err.contains("2 of 5 node(s)") && err.contains("→ stdout"),
            "{err}"
        );
        assert!(err.contains("token budget: 100"), "{err}");
        assert!(err.contains("omitted 3 node(s) (concept: 3)"), "{err}");
        assert!(err.contains("elided 1 description(s)"), "{err}");
    }

    /// With `--out` the pack is the file, the report is stdout, and stderr stays empty.
    #[test]
    fn to_a_file_the_report_takes_stdout() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("nested").join("llms.md");
        let p = pack(0);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        write_llms(&p, None, Some(&path), &mut out, &mut err).unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), p.text);
        let out = String::from_utf8(out).unwrap();
        assert!(out.starts_with("llms.txt written: 2 node(s)"), "{out}");
        assert!(out.contains(&path.display().to_string()), "{out}");
        assert!(!out.contains(&p.text), "{out}");
        assert!(err.is_empty(), "{}", String::from_utf8_lossy(&err));
    }

    /// #2984: only the report on stderr may be lost. The pack is what was asked for, and so is
    /// the report where it is what stdout holds.
    #[test]
    fn a_failed_write_to_stdout_is_an_error_and_one_to_stderr_is_not() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("llms.md");
        let p = pack(3);
        // A slice is a writer that is full from the start where it is empty.
        let full = || &mut [][..];

        let mut out = Vec::new();
        write_llms(&p, None, None, &mut out, &mut full()).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), p.text);

        for to in [None, Some(path.as_path())] {
            let failed = write_llms(&p, None, to, &mut full(), &mut Vec::new());
            assert!(failed.is_err(), "{to:?}");
        }
    }

    #[test]
    fn unix_to_iso_is_correct() {
        assert_eq!(unix_to_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(unix_to_iso(1_780_000_000), "2026-05-28T20:26:40Z");
    }

    /// What this function computed while Hinnant's algorithm was inlined here, kept
    /// verbatim so the fold onto [`crate::dates::civil_from_days`] has something to be
    /// differential against. Two spot values cannot distinguish two arrangements of this
    /// arithmetic; a century-and-a-third of them can.
    fn unix_to_iso_before_the_fold(secs: u64) -> String {
        let days = (secs / 86400) as i64;
        let rem = secs % 86400;
        let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if month <= 2 { y + 1 } else { y };
        format!("{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
    }

    /// 1970 → 2100 at 90,061-second steps: 45,525 timestamps, ~1.042 days apart.
    ///
    /// The stride is deliberately not a whole number of days. A day-aligned walk visits the
    /// same time-of-day forever and would not notice a seconds-of-day defect at all, and a
    /// stride that divides a week or a month lands on the same phase of every month length.
    /// This one drifts through both, so every month length, every leap year, the 1900-style
    /// century non-leap at 2100's edge and every hour of the day are all sampled.
    #[test]
    fn unix_to_iso_is_unchanged_by_the_fold() {
        const STEP: u64 = 90_061;
        const SAMPLES: u64 = 45_525;
        for i in 0..SAMPLES {
            let ts = i * STEP;
            assert_eq!(
                unix_to_iso(ts),
                unix_to_iso_before_the_fold(ts),
                "diverged at unix {ts}"
            );
        }
    }
}
