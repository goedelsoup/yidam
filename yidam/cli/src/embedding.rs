//! Naming an embedding model, in a build that may not be able to create an index.
//!
//! `resolve_model` lived in `cmd/index_build.rs`, which was gated on `index` because it needed
//! `lancedb` and therefore protoc. The read path needs the same function — embedding a query
//! means loading the same model the index was built with — and needed none of that. (#1287
//! later removed lancedb, and `index_build` is now in `vector-read` too.)
//!
//! So it moves, and the move is the one `deps.rs` already made:
//!
//! > Commit `99713ec` moved `load_lock` and `sha256_hex` out of `cmd/tonpa/` and into
//! > `deps.rs`, because `doctor` must read a lock in a build where `cmd::tonpa` does not
//! > exist — the feature buys the *network*, and reading a file and hashing it are not
//! > network operations.
//!
//! Here the feature buys the *build*, and naming a model is not building one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use anyhow::Result;
use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};

use crate::env::{self, Env};

/// The model an index is built with when `.yidam/config.toml` names none.
pub const DEFAULT_MODEL: &str = "Xenova/all-MiniLM-L6-v2";

/// The weights file a name listed more than once resolves to: the unquantized ONNX export.
///
/// `fastembed` lists a quantized variant under the same name as its full-precision one
/// (#1925): in 7.1.1 eleven names are listed twice or three times, and the list comes out of a
/// `HashMap` in a different order every process. So "the first entry with this name" was the
/// full-precision weights on one run and the quantized weights on the next. Every one of the
/// eleven has exactly one entry with this file, and fastembed documents each of the others as
/// "Quantized". A shared name with no entry of this file, or more than one, is refused rather
/// than guessed at.
pub const FULL_PRECISION_FILE: &str = "onnx/model.onnx";

/// One entry of the supported-models list, reduced to what choosing among them reads.
///
/// Its own type rather than fastembed's `ModelInfo` because that one is `#[non_exhaustive]`:
/// a test could not build a list of it in a chosen order.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub model: EmbeddingModel,
    pub dim: usize,
    /// The name a config or `--model` gives, fastembed's `model_code`.
    pub name: String,
    /// The weights file within the model repo, fastembed's `model_file`.
    pub file: String,
}

impl Variant {
    fn resolved(&self) -> (EmbeddingModel, i32, String) {
        (self.model.clone(), self.dim as i32, self.file.clone())
    }
}

/// Every model the linked `fastembed` supports, sorted by name and then weights file.
///
/// Sorted so nothing downstream can depend on the order fastembed's map yields.
pub fn variants() -> Vec<Variant> {
    let mut all: Vec<Variant> = TextEmbedding::list_supported_models()
        .into_iter()
        .map(|m| Variant {
            model: m.model,
            dim: m.dim,
            name: m.model_code,
            file: m.model_file,
        })
        .collect();
    all.sort_by(|a, b| (&a.name, &a.file).cmp(&(&b.name, &b.file)));
    all
}

/// The model this name refers to, its dimension, and its weights file.
///
/// A name listed once is that entry. A name listed more than once is its
/// [`FULL_PRECISION_FILE`] entry, on every run (#1925).
///
/// The error lists every model the linked `fastembed` supports, because the set is a property
/// of the build rather than of anything a person can look up — a name that worked against one
/// release can be gone in the next, and a bare "unknown model" would send the reader to the
/// wrong documentation.
pub fn resolve_model(name: &str) -> Result<(EmbeddingModel, i32, String)> {
    let all = variants();
    select(&all, name).map(Variant::resolved)
}

/// The model an index was built with: the variant of `name` whose weights file the index
/// recorded, so a query embeds with the weights its index was embedded with.
///
/// `recorded` is the index's `model_file`. `None` — an index with no readable
/// `embed.config.json`, built before the contract existed — resolves by name, as
/// [`resolve_model`] does. A recorded file that no variant of `name` has is refused, naming
/// both: embedding with other weights would rank against a different space without saying so.
pub fn resolve_recorded(
    name: &str,
    recorded: Option<&str>,
) -> Result<(EmbeddingModel, i32, String)> {
    let all = variants();
    select_recorded(&all, name, recorded).map(Variant::resolved)
}

/// [`resolve_model`] over a given list, in whatever order it comes.
pub fn select<'a>(all: &'a [Variant], name: &str) -> Result<&'a Variant> {
    let named: Vec<&Variant> = all.iter().filter(|v| v.name == name).collect();
    match named.as_slice() {
        [] => Err(unknown(all, name)),
        [only] => Ok(only),
        several => {
            let full: Vec<&&Variant> = several
                .iter()
                .filter(|v| v.file == FULL_PRECISION_FILE)
                .collect();
            match full.as_slice() {
                [one] => Ok(one),
                _ => Err(anyhow::anyhow!(
                    "model {name:?} is listed {} times by this build's fastembed, with the \
                     weights files {}, and the one it resolves to is the entry whose file is \
                     {FULL_PRECISION_FILE:?}. {} of them is, so this build cannot tell which \
                     weights the name means.",
                    several.len(),
                    files_of(several),
                    if full.is_empty() {
                        "None"
                    } else {
                        "More than one"
                    },
                )),
            }
        }
    }
}

/// [`resolve_recorded`] over a given list, in whatever order it comes.
pub fn select_recorded<'a>(
    all: &'a [Variant],
    name: &str,
    recorded: Option<&str>,
) -> Result<&'a Variant> {
    let Some(file) = recorded else {
        return select(all, name);
    };
    let named: Vec<&Variant> = all.iter().filter(|v| v.name == name).collect();
    if named.is_empty() {
        return Err(unknown(all, name));
    }
    let matching: Vec<&&Variant> = named.iter().filter(|v| v.file == file).collect();
    match matching.as_slice() {
        [one] => Ok(one),
        [] => Err(anyhow::anyhow!(
            "the index was built with model {name:?} from the weights file {file:?}, which no \
             variant of that name in this build has (it knows {}). Rebuild the index with \
             `yidam index build`, or query it with a build whose fastembed has those weights.",
            files_of(&named),
        )),
        several => Err(anyhow::anyhow!(
            "the index was built with model {name:?} from the weights file {file:?}, which \
             this build's fastembed lists {} times under that name, so it cannot tell which \
             variant to load.",
            several.len(),
        )),
    }
}

fn files_of(variants: &[&Variant]) -> String {
    let mut files: Vec<&str> = variants.iter().map(|v| v.file.as_str()).collect();
    files.sort_unstable();
    files
        .iter()
        .map(|f| format!("{f:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn unknown(all: &[Variant], name: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "unknown model {name:?}\n\nSupported models:\n{}",
        supported_list(all)
    )
}

/// The supported names, one line each, sorted, each once. A name with more than one weights
/// file says which one it resolves to.
pub fn supported_list(all: &[Variant]) -> String {
    let mut by_name: BTreeMap<&str, Vec<&Variant>> = BTreeMap::new();
    for v in all {
        by_name.entry(v.name.as_str()).or_default().push(v);
    }
    by_name
        .into_iter()
        .map(|(name, entries)| {
            if entries.len() == 1 {
                return format!("  {name}");
            }
            match select(all, name) {
                Ok(chosen) => format!(
                    "  {name} (resolves to {}; also listed with {})",
                    chosen.file,
                    entries
                        .iter()
                        .filter(|v| v.file != chosen.file)
                        .map(|v| v.file.as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                Err(_) => format!(
                    "  {name} (listed with {}; refused, as no single one is \
                     {FULL_PRECISION_FILE})",
                    entries
                        .iter()
                        .map(|v| v.file.as_str())
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Load `model` to embed with, or say why this machine cannot.
///
/// Every embedder in the binary is made here, so the one target that links ONNX Runtime at run
/// time rather than at build time — x86_64-apple-darwin, for which `ort` publishes no prebuilt
/// (see the per-target tables in Cargo.toml) — has one place to check for it. `ort` *panics*
/// when that library is missing; checking first turns the panic into an error, which `retrieve`
/// already degrades on and `index-build` already reports.
pub fn load(model: EmbeddingModel, runtime: &Runtime) -> Result<TextEmbedding> {
    self::runtime(runtime)?;
    Ok(TextEmbedding::try_new(runtime.options(model))?)
}

/// The directory, under a corpus root, the model is cached in when nothing names one.
///
/// fastembed's own default, `.fastembed_cache`, but resolved from the corpus root rather than
/// the working directory: a server started elsewhere — an MCP client launching `yidam serve`
/// from its own directory — otherwise fetched the model again into wherever it happened to be,
/// and failed offline though a copy sat beside the corpus (#1516). Both `.gitignore`s already
/// list the name.
pub const DEFAULT_CACHE_DIR: &str = ".fastembed_cache";

/// Where the embedding model is cached for the corpus at `root`.
///
/// `[index] cache_dir` first, relative to `root` when it is relative; then
/// `FASTEMBED_CACHE_DIR`, blank being unset; then [`DEFAULT_CACHE_DIR`] under `root`. One
/// answer for every reader — `index-build`, a search, `model fetch` — because a cache one of
/// them seeds and another does not look in is a download the second one still needs.
///
/// `HF_HOME` is not read here, and still wins: fastembed prefers it to any directory it is
/// handed. That is fastembed's precedence, documented beside the key rather than overridden.
pub fn cache_dir(root: &Path, index: &crate::config::IndexConfig, env: &Env) -> PathBuf {
    cache_dir_from(root, index.cache_dir.as_deref(), env)
}

fn cache_dir_from(root: &Path, configured: Option<&Path>, env: &Env) -> PathBuf {
    match (configured, env.path(&env::FASTEMBED_CACHE_DIR)) {
        (Some(dir), _) => root.join(dir),
        (None, Some(dir)) => dir,
        (None, _) => root.join(DEFAULT_CACHE_DIR),
    }
}

/// How ONNX Runtime is set up for one embedder: `[index] threads` and `session_options`, and
/// where its model is cached.
///
/// The runtime keys are fastembed's own defaults on the query path, which is what every query
/// embeds with. Only `index-build` reads them (#1427): a build embeds every record at once, and
/// a machine where that stalls needs a way to change how it runs that does not need a new
/// binary. The cache is read by both, from [`cache_dir`].
#[derive(Debug, Default, Clone)]
pub struct Runtime {
    pub threads: Option<usize>,
    pub session_options: BTreeMap<String, String>,
    /// `None` is fastembed's own choice, which is relative to the working directory.
    pub cache_dir: Option<PathBuf>,
    /// `ORT_DYLIB_PATH`, read where the runtime is described so [`load`] reads no environment.
    /// Only the one target that loads ONNX Runtime at run time uses it; `None` there is the
    /// loader's own search for `libonnxruntime.dylib`.
    pub ort_dylib: Option<PathBuf>,
    /// `ORT_LOG`, for [`log_through_queue`]. `None` is `ort`'s own default, `error`.
    pub ort_log: Option<String>,
}

/// The ONNX Runtime library `ORT_DYLIB_PATH` names, blank being unset.
fn ort_dylib(env: &Env) -> Option<PathBuf> {
    env.path(&env::ORT_DYLIB_PATH)
}

/// What `ORT_LOG` says, exactly as set. `ort` compares it untrimmed and so does every other
/// command, through `ort` (#2911). One that is not UTF-8 says nothing, as `ort` has it.
fn ort_log(env: &Env) -> Option<String> {
    env.raw(&env::ORT_LOG)?.to_str().map(str::to_string)
}

impl Runtime {
    /// What `index-build` embeds with: every key `[index]` declares.
    pub(crate) fn from_config(root: &Path, index: &crate::config::IndexConfig, env: &Env) -> Self {
        Self {
            threads: index.threads,
            session_options: index.session_options.clone(),
            cache_dir: Some(cache_dir(root, index, env)),
            ort_dylib: ort_dylib(env),
            ort_log: ort_log(env),
        }
    }

    /// What a search embeds a query with: fastembed's defaults, reading the corpus's cache.
    pub(crate) fn for_query(root: &Path, index: &crate::config::IndexConfig, env: &Env) -> Self {
        Self {
            cache_dir: Some(cache_dir(root, index, env)),
            ort_dylib: ort_dylib(env),
            ort_log: ort_log(env),
            ..Self::default()
        }
    }

    fn options(&self, model: EmbeddingModel) -> TextInitOptions {
        let mut options = TextInitOptions::new(model);
        if let Some(dir) = &self.cache_dir {
            options = options.with_cache_dir(dir.clone());
        }
        if let Some(n) = self.threads {
            options = options.with_intra_threads(n);
        }
        for (key, value) in &self.session_options {
            options = options.with_session_config(key, value);
        }
        options
    }

    /// One line for `index-build` to print, so a slow build says what it was running with.
    pub fn describe(&self) -> String {
        let threads = match self.threads {
            None => "one per core".to_string(),
            Some(0) => "ONNX Runtime's choice".to_string(),
            Some(n) => n.to_string(),
        };
        let entries = self
            .session_options
            .iter()
            .map(|(k, v)| format!(", {k}={v}"))
            .collect::<String>();
        format!("threads: {threads}{entries}")
    }
}

/// The batch `index-build` uses when `[index] batch_size` names none: one record per call,
/// which is how every query is embedded (#1428).
///
/// The default model quantizes its activations with one scale over the whole input, padding
/// included, so in a batch of 256 a record's vector depended on the 255 beside it. An index
/// built that way was in a slightly different space from the queries searching it — on 1,808
/// records, a median cosine of 0.994 to the same text embedded alone, and a record used as its
/// own query kept 92% of its top ten on average and 40% at worst. It also moved when a record
/// was added or renamed, because that reshuffled the batches after it.
///
/// One at a time costs nothing that was measured: no padding to the longest record meant 23s
/// instead of 43s, and a peak of 0.2 GB resident instead of 12 GB.
pub const DEFAULT_BATCH_SIZE: usize = 1;

/// Embed `texts` a batch at a time, calling `progress(done, total)` after each.
///
/// The batches are `index-build`'s and not fastembed's for the progress alone: one
/// `embed` over every record printed nothing until it returned, and #1427's build ran 32
/// minutes looking exactly as stalled as it was. `embed` is the model's, passed in so the
/// batching can be tested without one.
pub fn embed_in_batches<E>(
    texts: &[String],
    batch_size: usize,
    mut embed: E,
    mut progress: impl FnMut(usize, usize),
) -> Result<Vec<Vec<f32>>>
where
    E: FnMut(Vec<String>) -> Result<Vec<Vec<f32>>>,
{
    anyhow::ensure!(batch_size > 0, "`[index] batch_size` must be at least 1");
    let mut out = Vec::with_capacity(texts.len());
    for chunk in texts.chunks(batch_size) {
        let got = embed(chunk.to_vec())?;
        anyhow::ensure!(
            got.len() == chunk.len(),
            "the model returned {} vector(s) for a batch of {}",
            got.len(),
            chunk.len()
        );
        out.extend(got);
        progress(out.len(), texts.len());
    }
    Ok(out)
}

/// Every target but one links ONNX Runtime statically, so there is nothing to find.
#[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
fn runtime(runtime: &Runtime) -> Result<()> {
    log_through_queue(ort::init(), runtime)
}

/// Under `serve --http`, send ONNX Runtime's own lines through the queue in front of stderr.
///
/// It is native code with a logger of its own, so on a pipe that nobody reads its write waits, on
/// the thread that is embedding (#2871). Every other command leaves it that logger.
///
/// `ort` reads `ORT_LOG` only for the logger it gives by default, and asks for every line where
/// it is given another. So the level is read and set here. The check in the closure is for the
/// lines said while the environment is made, before there is a level to set.
fn log_through_queue(
    environment: ort::environment::EnvironmentBuilder,
    runtime: &Runtime,
) -> Result<()> {
    if !crate::stderr::is_queued() {
        return Ok(());
    }
    // One for each process: the second embedder finds the first one's.
    static DONE: Mutex<bool> = Mutex::new(false);
    once_it_succeeds(&DONE, || {
        let least = least_severe(runtime.ort_log.as_deref());
        environment
            .with_logger(std::sync::Arc::new(move |level, _, _, at, message| {
                if level >= least {
                    for line in prefixed(level, at, message) {
                        crate::stderr::log_line!("{line}");
                    }
                }
            }))
            .commit();
        ort::environment::Environment::current()?.set_log_level(least);
        Ok(())
    })
}

/// Run `f` unless it has succeeded before. A caller who comes while it runs waits for it.
///
/// ONNX Runtime takes its options once, and the environment made of them may still fail. So a
/// second call has to go on to the level even though the options are already there (#2911).
fn once_it_succeeds(done: &Mutex<bool>, f: impl FnOnce() -> Result<()>) -> Result<()> {
    let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
    if !*done {
        f()?;
        *done = true;
    }
    Ok(())
}

/// What ONNX Runtime said, with where it came from on each line of it, so that a line in the
/// middle of a message is known for ONNX Runtime's too (#2911).
fn prefixed<'a>(
    level: ort::logging::LogLevel,
    at: &'a str,
    message: &'a str,
) -> impl Iterator<Item = String> + 'a {
    // A message with nothing in it is still one line.
    message
        .trim_end()
        .split('\n')
        .map(move |line| format!("onnxruntime: {level:?}: {} ({at})", line.trim_end()))
}

/// What `ort` takes a value of `ORT_LOG` to mean: these five words, and `error` for any other.
fn least_severe(ort_log: Option<&str>) -> ort::logging::LogLevel {
    use ort::logging::LogLevel;
    match ort_log {
        Some("verbose") => LogLevel::Verbose,
        Some("info") => LogLevel::Info,
        Some("warning") => LogLevel::Warning,
        Some("fatal") => LogLevel::Fatal,
        _ => LogLevel::Error,
    }
}

/// Load `libonnxruntime.dylib` the way `ort` would, through `ort`'s own fallible entry point.
///
/// `ort::init_from` fills the same once-cell that `ort` later reads instead of loading the
/// library itself, so a success here is the load fastembed uses, and a failure is returned
/// rather than becoming `ort`'s `expect`. Its version check is the one that matters: fastembed
/// asks for ONNX Runtime API 24, so an older library is refused here by name.
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
fn runtime(runtime: &Runtime) -> Result<()> {
    let path = runtime
        .ort_dylib
        .clone()
        .unwrap_or_else(|| PathBuf::from("libonnxruntime.dylib"));
    match ort::init_from(&path) {
        Ok(environment) => log_through_queue(environment, runtime),
        Err(e) => Err(anyhow::anyhow!(
            "no usable ONNX Runtime at {path:?} ({e}). On an Intel Mac yidam loads it at run \
             time: `brew install onnxruntime`, or set ORT_DYLIB_PATH to a libonnxruntime.dylib \
             of version 1.24 or newer"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ort`'s own reading of the variable is an exact match, so a space is another word (#2911).
    #[test]
    fn the_log_level_is_read_exactly_as_ort_reads_it() {
        use ort::logging::LogLevel;
        for (value, level) in [
            ("info", LogLevel::Info),
            (" info", LogLevel::Error),
            ("info ", LogLevel::Error),
            ("INFO", LogLevel::Error),
            ("", LogLevel::Error),
        ] {
            let read = ort_log(&Env::of(&[("ORT_LOG", value)]));
            assert_eq!(least_severe(read.as_deref()), level, "{value:?}");
        }
        assert_eq!(ort_log(&Env::default()), None);
    }

    #[test]
    fn every_line_of_a_message_says_whose_it_is() {
        let said =
            |message| prefixed(ort::logging::LogLevel::Info, "a.cc:1", message).collect::<Vec<_>>();
        assert_eq!(said("one"), ["onnxruntime: Info: one (a.cc:1)"]);
        assert_eq!(
            said("one\r\ntwo\n"),
            [
                "onnxruntime: Info: one (a.cc:1)",
                "onnxruntime: Info: two (a.cc:1)"
            ]
        );
        assert_eq!(said(""), ["onnxruntime: Info:  (a.cc:1)"]);
    }

    /// The environment that cannot be made the first time is made the second, level and all.
    #[test]
    fn what_failed_is_tried_again_and_what_succeeded_is_not() {
        let done = Mutex::new(false);
        let mut ran = 0;
        let mut run = |result| {
            once_it_succeeds(&done, || {
                ran += 1;
                result
            })
        };
        assert!(run(Err(anyhow::anyhow!("no environment"))).is_err());
        assert!(run(Ok(())).is_ok());
        assert!(run(Err(anyhow::anyhow!("not reached"))).is_ok());
        assert_eq!(ran, 2);
    }

    /// The default the config falls back to has to be one this build can actually resolve, or
    /// every index build and every query fails on a name nobody chose.
    #[test]
    fn the_default_model_resolves_in_this_build() {
        assert!(resolve_model(DEFAULT_MODEL).is_ok());
    }

    /// An unknown name lists what is available. The set depends on the linked `fastembed`, so
    /// a reader cannot look it up anywhere but here.
    #[test]
    fn an_unknown_model_names_the_ones_that_exist() {
        let e = resolve_model("not-a-model").unwrap_err().to_string();
        assert!(e.contains("unknown model"), "{e}");
        assert!(e.contains(DEFAULT_MODEL), "lists a real one: {e}");
    }

    /// Every name the linked fastembed lists more than once, the weights files it lists it
    /// with, and the one the name resolves to (#1925).
    ///
    /// Read off fastembed 7.1.1's `src/models/text_embedding.rs`. A fastembed whose list adds,
    /// drops or changes a shared name fails here rather than quietly changing what a config
    /// that names one embeds with.
    const SHARED: &[(&str, &[&str], &str)] = &[
        (
            "Alibaba-NLP/gte-base-en-v1.5",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "Alibaba-NLP/gte-large-en-v1.5",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "Snowflake/snowflake-arctic-embed-m",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "Xenova/all-MiniLM-L12-v2",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "mixedbread-ai/mxbai-embed-large-v1",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "nomic-ai/nomic-embed-text-v1.5",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "onnx-community/embeddinggemma-300m-ONNX",
            &[
                "onnx/model.onnx",
                "onnx/model_q4.onnx",
                "onnx/model_quantized.onnx",
            ],
            "onnx/model.onnx",
        ),
        (
            "snowflake/snowflake-arctic-embed-l",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "snowflake/snowflake-arctic-embed-m-long",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "snowflake/snowflake-arctic-embed-s",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
        (
            "snowflake/snowflake-arctic-embed-xs",
            &["onnx/model.onnx", "onnx/model_quantized.onnx"],
            "onnx/model.onnx",
        ),
    ];

    /// The shared names this build's fastembed lists, with their files, straight from the
    /// list rather than through anything this module decides.
    fn shared_in_this_build() -> BTreeMap<String, Vec<String>> {
        let mut by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for m in TextEmbedding::list_supported_models() {
            by_name.entry(m.model_code).or_default().push(m.model_file);
        }
        by_name.retain(|_, files| files.len() > 1);
        for files in by_name.values_mut() {
            files.sort();
        }
        by_name
    }

    /// Each of the eleven shared names resolves to its full-precision weights (#1925), and the
    /// table is the whole of what fastembed shares.
    #[test]
    fn every_shared_name_resolves_to_its_full_precision_weights() {
        let expected: BTreeMap<String, Vec<String>> = SHARED
            .iter()
            .map(|(name, files, _)| {
                (
                    name.to_string(),
                    files.iter().map(|f| f.to_string()).collect(),
                )
            })
            .collect();
        assert_eq!(
            shared_in_this_build(),
            expected,
            "the linked fastembed shares a different set of names than this table holds; \
             decide what each new one resolves to and update SHARED"
        );
        for (name, _, file) in SHARED {
            let (_, _, got) = resolve_model(name).unwrap();
            assert_eq!(&got, file, "{name}");
        }
    }

    /// The answer is the same on every call in one process.
    #[test]
    fn resolution_is_stable_within_a_process() {
        for (name, _, _) in SHARED {
            let first = resolve_model(name).unwrap();
            for _ in 0..200 {
                assert_eq!(resolve_model(name).unwrap(), first, "{name}");
            }
        }
    }

    fn variant(model: EmbeddingModel, name: &str, file: &str) -> Variant {
        Variant {
            model,
            dim: 768,
            name: name.to_string(),
            file: file.to_string(),
        }
    }

    /// A hand-built list with the shared name's entries in both orders, so the choice cannot
    /// lean on the order fastembed's map happens to yield.
    fn both_orders() -> [Vec<Variant>; 2] {
        let list = vec![
            variant(
                EmbeddingModel::GTEBaseENV15Q,
                "Alibaba-NLP/gte-base-en-v1.5",
                "onnx/model_quantized.onnx",
            ),
            variant(
                EmbeddingModel::GTEBaseENV15,
                "Alibaba-NLP/gte-base-en-v1.5",
                "onnx/model.onnx",
            ),
            variant(
                EmbeddingModel::AllMiniLML6V2Q,
                "Xenova/all-MiniLM-L6-v2",
                "onnx/model_quantized.onnx",
            ),
        ];
        let mut reversed = list.clone();
        reversed.reverse();
        [list, reversed]
    }

    /// Selection reads the file, never the position.
    #[test]
    fn selection_does_not_depend_on_list_order() {
        for list in both_orders() {
            let chosen = select(&list, "Alibaba-NLP/gte-base-en-v1.5").unwrap();
            assert_eq!(chosen.model, EmbeddingModel::GTEBaseENV15);
            assert_eq!(chosen.file, "onnx/model.onnx");
            // A name listed once is that entry, whatever its file.
            let only = select(&list, "Xenova/all-MiniLM-L6-v2").unwrap();
            assert_eq!(only.file, "onnx/model_quantized.onnx");
        }
        let [a, b] = both_orders();
        assert_eq!(
            select(&a, "no-such/model").unwrap_err().to_string(),
            select(&b, "no-such/model").unwrap_err().to_string(),
            "the refusal is the same text whatever order the list came in"
        );
    }

    /// A shared name with no full-precision entry is refused, not guessed at.
    #[test]
    fn a_shared_name_without_the_full_precision_file_is_refused() {
        let list = vec![
            variant(
                EmbeddingModel::GTEBaseENV15Q,
                "x/y",
                "onnx/model_quantized.onnx",
            ),
            variant(EmbeddingModel::GTEBaseENV15, "x/y", "onnx/model_fp16.onnx"),
        ];
        let e = select(&list, "x/y").unwrap_err().to_string();
        assert!(e.contains("\"x/y\" is listed 2 times"), "{e}");
        assert!(e.contains("onnx/model_fp16.onnx"), "{e}");
        assert!(
            supported_list(&list).contains("refused"),
            "{}",
            supported_list(&list)
        );
    }

    /// A query loads the variant its index recorded (#1925): the quantized one for an index
    /// built with it, the full-precision one for an index built with that, and the name's own
    /// answer for an index that recorded nothing. A file no variant has is refused by name.
    #[test]
    fn a_query_follows_the_file_its_index_recorded() {
        let name = "Alibaba-NLP/gte-base-en-v1.5";
        for list in both_orders() {
            let q = select_recorded(&list, name, Some("onnx/model_quantized.onnx")).unwrap();
            assert_eq!(q.model, EmbeddingModel::GTEBaseENV15Q);
            let f = select_recorded(&list, name, Some("onnx/model.onnx")).unwrap();
            assert_eq!(f.model, EmbeddingModel::GTEBaseENV15);
            let none = select_recorded(&list, name, None).unwrap();
            assert_eq!(none.model, EmbeddingModel::GTEBaseENV15);
        }

        // The same against the linked fastembed, through the function the query path calls.
        for (name, files, _) in SHARED {
            for file in *files {
                let (_, _, got) = resolve_recorded(name, Some(file)).unwrap();
                assert_eq!(&got, file, "{name}");
            }
        }
        let (model, _, _) = resolve_recorded(name, Some("onnx/model_quantized.onnx")).unwrap();
        assert_eq!(model, EmbeddingModel::GTEBaseENV15Q);

        let e = resolve_recorded(name, Some("onnx/model_int8.onnx"))
            .unwrap_err()
            .to_string();
        assert!(e.contains(&format!("{name:?}")), "names the model: {e}");
        assert!(
            e.contains("\"onnx/model_int8.onnx\""),
            "names the file: {e}"
        );
        let e = resolve_recorded("no-such/model", Some("onnx/model.onnx"))
            .unwrap_err()
            .to_string();
        assert!(e.contains("unknown model"), "{e}");
    }

    /// The `Supported models:` list is sorted, names each model once, and says which file a
    /// shared name resolves to.
    #[test]
    fn the_supported_list_is_sorted_and_names_each_model_once() {
        let e = resolve_model("no-such/model").unwrap_err().to_string();
        let (_, list) = e
            .split_once("Supported models:\n")
            .unwrap_or_else(|| panic!("{e}"));
        let names: Vec<&str> = list
            .lines()
            .map(|l| l.split_whitespace().next().unwrap_or_default())
            .collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(names, sorted, "sorted, each once:\n{list}");
        assert_eq!(names.len(), shared_names_and_singles());
        for (name, _, file) in SHARED {
            let line = list
                .lines()
                .find(|l| l.split_whitespace().next() == Some(name))
                .unwrap();
            assert!(line.contains(&format!("resolves to {file}")), "{line}");
        }
        assert_eq!(
            resolve_model("no-such/model").unwrap_err().to_string(),
            e,
            "byte-identical when asked again"
        );
    }

    fn shared_names_and_singles() -> usize {
        TextEmbedding::list_supported_models()
            .into_iter()
            .map(|m| m.model_code)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }

    /// The default still resolves to the quantized MiniLM it always has: it is listed once.
    #[test]
    fn the_default_resolves_to_what_it_did() {
        let (model, dim, file) = resolve_model(DEFAULT_MODEL).unwrap();
        assert_eq!(model, EmbeddingModel::AllMiniLML6V2Q);
        assert_eq!(dim, 384);
        assert_eq!(file, "onnx/model_quantized.onnx");
    }

    /// The config's keys reach the options fastembed builds the session from (#1427). A key
    /// that parsed and never got here is one a stalled machine would set and watch do nothing.
    #[test]
    fn the_config_reaches_the_session_options() {
        let index: crate::config::IndexConfig =
            toml::from_str("threads = 0\nsession_options = { \"mlas.disable_kleidiai\" = \"1\" }")
                .unwrap();
        let runtime = Runtime::from_config(Path::new("/corpus"), &index, &Env::default());
        let options = runtime.options(EmbeddingModel::AllMiniLML6V2);
        assert_eq!(options.intra_threads, Some(0));
        assert_eq!(
            options.session_config,
            vec![("mlas.disable_kleidiai".to_string(), "1".to_string())]
        );
        assert_eq!(
            runtime.describe(),
            "threads: ONNX Runtime's choice, mlas.disable_kleidiai=1"
        );
    }

    /// `ORT_DYLIB_PATH` is read where the runtime is described (#2241), on every target, so
    /// the one that loads the library at run time is handed a path and reads no environment.
    #[test]
    fn the_runtime_library_is_read_from_the_environment_handed_in() {
        let set = Env::of(&[(env::ORT_DYLIB_PATH.name, " /opt/ort/libonnxruntime.dylib ")]);
        assert_eq!(
            ort_dylib(&set),
            Some(PathBuf::from("/opt/ort/libonnxruntime.dylib"))
        );
        assert_eq!(ort_dylib(&Env::default()), None);
        for blank in ["", "  "] {
            let env = Env::of(&[(env::ORT_DYLIB_PATH.name, blank)]);
            assert_eq!(ort_dylib(&env), None, "{blank:?}");
        }
    }

    /// Both constructors carry it, and the cache with it, from one environment.
    #[test]
    fn both_runtimes_carry_the_library_and_the_cache() {
        let root = Path::new("/corpus");
        let index = crate::config::IndexConfig::default();
        let env = Env::of(&[
            (env::ORT_DYLIB_PATH.name, "/opt/ort/lib.dylib"),
            (env::FASTEMBED_CACHE_DIR.name, "/models"),
        ]);
        for runtime in [
            Runtime::from_config(root, &index, &env),
            Runtime::for_query(root, &index, &env),
        ] {
            assert_eq!(runtime.ort_dylib, Some(PathBuf::from("/opt/ort/lib.dylib")));
            assert_eq!(runtime.cache_dir, Some(PathBuf::from("/models")));
        }
        let bare = Runtime::for_query(root, &index, &Env::default());
        assert_eq!(bare.ort_dylib, None);
        assert_eq!(bare.cache_dir, Some(root.join(DEFAULT_CACHE_DIR)));
    }

    /// The cache resolves from the corpus root, never the working directory (#1516): a
    /// configured relative path is under the root, an absolute one is itself, and with
    /// nothing configured the environment is read before the root's `.fastembed_cache`.
    #[test]
    fn the_cache_is_found_from_the_corpus_root() {
        let root = Path::new("/corpus");
        let none = Env::default();
        let set = Env::of(&[(env::FASTEMBED_CACHE_DIR.name, " /env ")]);
        assert_eq!(
            cache_dir_from(root, None, &none),
            PathBuf::from("/corpus/.fastembed_cache")
        );
        assert_eq!(
            cache_dir_from(root, Some(Path::new("models")), &set),
            PathBuf::from("/corpus/models"),
            "the config key beats the environment"
        );
        assert_eq!(
            cache_dir_from(root, Some(Path::new("/shared/models")), &none),
            PathBuf::from("/shared/models")
        );
        assert_eq!(
            cache_dir_from(root, None, &set),
            PathBuf::from("/env"),
            "read trimmed"
        );
        for blank in ["", "  "] {
            assert_eq!(
                cache_dir_from(
                    root,
                    None,
                    &Env::of(&[(env::FASTEMBED_CACHE_DIR.name, blank)])
                ),
                PathBuf::from("/corpus/.fastembed_cache"),
                "a blank variable names nothing"
            );
        }
    }

    /// Absent keys leave fastembed's defaults alone, so a corpus that sets nothing builds the
    /// index it built before.
    #[test]
    fn an_empty_config_is_fastembeds_default() {
        let options = Runtime::default().options(EmbeddingModel::AllMiniLML6V2);
        assert_eq!(options.intra_threads, None);
        assert!(options.session_config.is_empty());
    }

    /// Every text comes back once and in order, progress is reported after every batch, and a
    /// short final batch counts too.
    #[test]
    fn batches_cover_every_text_in_order() {
        let texts: Vec<String> = (0..7).map(|i| i.to_string()).collect();
        let mut sizes = Vec::new();
        let mut reported = Vec::new();
        let out = embed_in_batches(
            &texts,
            3,
            |batch| {
                sizes.push(batch.len());
                Ok(batch.iter().map(|t| vec![t.parse().unwrap()]).collect())
            },
            |done, total| reported.push((done, total)),
        )
        .unwrap();
        assert_eq!(sizes, [3, 3, 1]);
        assert_eq!(reported, [(3, 7), (6, 7), (7, 7)]);
        let order: Vec<f32> = out.iter().map(|v| v[0]).collect();
        assert_eq!(order, [0., 1., 2., 3., 4., 5., 6.]);
    }

    /// With no `batch_size` set, every record reaches the model alone, the way a query does
    /// (#1428). A default above one puts the index in a different space from its queries.
    #[test]
    fn the_default_embeds_each_record_alone() {
        let texts: Vec<String> = (0..5).map(|i| i.to_string()).collect();
        let mut sizes = Vec::new();
        embed_in_batches(
            &texts,
            DEFAULT_BATCH_SIZE,
            |batch| {
                sizes.push(batch.len());
                Ok(batch.iter().map(|_| vec![0.]).collect())
            },
            |_, _| {},
        )
        .unwrap();
        assert_eq!(sizes, [1, 1, 1, 1, 1]);
    }

    /// A zero batch would loop on nothing; it is refused by name instead.
    #[test]
    fn a_zero_batch_is_refused() {
        let e = embed_in_batches(&["a".into()], 0, |_| Ok(vec![]), |_, _| {}).unwrap_err();
        assert!(e.to_string().contains("batch_size"), "{e}");
    }

    /// A model answering a batch with the wrong number of vectors would misalign every row
    /// after it with its record.
    #[test]
    fn a_short_answer_is_an_error() {
        let e = embed_in_batches(
            &["a".into(), "b".into()],
            2,
            |_| Ok(vec![vec![0.]]),
            |_, _| {},
        )
        .unwrap_err();
        assert!(
            e.to_string().contains("1 vector(s) for a batch of 2"),
            "{e}"
        );
    }
}
