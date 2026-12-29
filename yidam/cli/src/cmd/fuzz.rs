//! What each fuzz target does with its bytes (#2544).
//!
//! `docs/threat-model.md` names the parsers in this binary that read bytes another party
//! wrote. Each has a function here and a one-line target in `yidam/cli/fuzz/fuzz_targets/`
//! that calls it. The functions live in the crate and not in the targets because the parsers
//! are private modules: a target is a crate of its own and could not reach them. They sit in
//! the command layer because some of those parsers do.
//!
//! Compiled for the fuzzers (`cargo fuzz` passes `--cfg fuzzing`) and for this crate's own
//! tests, so no build anyone installs carries it. The tests below run every function over its
//! committed seeds on each pull request, and `tests/gates/threat_model.rs` holds the list to
//! the targets and to the document. The search itself runs weekly, in
//! `.github/workflows/fuzz.yml`.
//!
//! # What a target asserts
//!
//! That the parser returns: no panic, no abort, no hang, no allocation past the fuzzer's
//! memory limit. Where the parser promises more, the target asserts that too, and each
//! function says what.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::cmd::lint::citations;
use crate::cmd::run::exec::Scratch;

/// A target's name, which is also its seed directory's, and what it runs.
pub type Target = (&'static str, fn(&[u8]));

/// Every target. `cargo fuzz list` prints the same names.
pub const TARGETS: &[Target] = &[
    #[cfg(feature = "serve-http")]
    ("bearer_token", bearer_token),
    ("bundle", bundle),
    ("citation_span", citation_span),
    ("front_matter", front_matter),
    ("node", node),
    ("ontology", ontology),
    ("query", query),
    ("yaml", yaml),
    ("zip_member", zip_member),
];

/// A scratch directory, or a panic: a target that cannot make one has tested nothing.
fn scratch() -> Scratch {
    match Scratch::new("fuzz") {
        Ok(s) => s,
        Err(e) => panic!("no scratch directory to fuzz in: {e:#}"),
    }
}

/// The bearer token an HTTP client sends `serve --http --oauth`.
///
/// Asserts that no input is admitted: a fuzzer holds no signing step, so a token that verifies
/// is one the check should have refused.
#[cfg(feature = "serve-http")]
pub fn bearer_token(data: &[u8]) {
    let token = String::from_utf8_lossy(data);
    let subject = crate::cmd::serve::oauth::fuzz_verify(&token);
    assert!(subject.is_none(), "an unsigned token was admitted");
}

/// A `.yiz` another corpus published, unpacked.
///
/// The first byte chooses the form. Even: the rest is the gzip stream, as fetched. Odd: the
/// rest is the tar inside it and is compressed here, because a mutated gzip stream fails its
/// own checksum before the tar reader sees anything.
///
/// Asserts that everything written is inside the directory the bundle was unpacked into, and
/// that nothing written is a link out of it.
pub fn bundle(data: &[u8]) {
    let Some((form, rest)) = data.split_first() else {
        return;
    };
    let archive = if form % 2 == 0 {
        rest.to_vec()
    } else {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        match gz.write_all(rest).and_then(|()| gz.finish()) {
            Ok(bytes) => bytes,
            Err(e) => panic!("compressing into memory failed: {e}"),
        }
    };
    let tmp = scratch();
    let _ = crate::deps::extract_bundle(&archive, &tmp.path().join("bundle"));
    let beside: Vec<PathBuf> = std::fs::read_dir(tmp.path())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name() != Some("bundle".as_ref()))
        .collect();
    assert!(beside.is_empty(), "written outside the bundle: {beside:?}");
    for entry in walkdir::WalkDir::new(tmp.path()).into_iter().flatten() {
        assert!(
            !entry.path_is_symlink(),
            "a bundle wrote a link: {}",
            entry.path().display()
        );
    }
}

/// A cited span, looked for in the text of the node it cites.
///
/// The bytes are the span up to the first NUL and the node after it. The local reading and the
/// dependency reading both run, since a dependency's nodes are the ones another party wrote.
pub fn citation_span(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let (span, node) = text.split_once('\0').unwrap_or((&text, &text));
    let fields = ["description".to_string(), "claims".to_string()];
    let _ = crate::citation::local::governing(node, span, &fields);
    let _ = crate::citation::truncate(span);

    let cite = crate::parse::ExternalCitation {
        package: Some("up".into()),
        node: Some("concept/a".into()),
        span: Some(span.to_string()),
        ..Default::default()
    };
    let up = citations::Installed {
        corpus_dir: PathBuf::from("up"),
        kind: crate::deps::DependencyKind::Fetched,
        pin: None,
        nodes: citations::Nodes::Snapshot(BTreeMap::from([(
            "concept/a".to_string(),
            node.to_string(),
        )])),
    };
    let _ = citations::findings(&cite, &BTreeMap::from([("up".to_string(), up)]));
}

/// A catalog entry, skill or seed: a header between fences, then markdown.
///
/// Asserts that the split puts back together the text it took apart.
pub fn front_matter(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    if let Ok(Some(split)) = crate::parse::split_frontmatter(&text) {
        assert!(text[split.yaml_offset..].starts_with(split.yaml));
        assert_eq!(&text[split.body_offset..], split.body);
    }
    let _ = crate::parse::parse_frontmatter_reporting(&text);
    let _ = crate::parse::frontmatter_body(&text);
    let _ = crate::prose_link::prose_links("catalog/a.md", Path::new("catalog"), &text);
}

/// A corpus node: its YAML, its claims, its finding records and its REGEN blocks.
///
/// Asserts that masking the records keeps every byte offset, which readers rely on to lay a
/// span found in the masked text against the file.
pub fn node(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let read = crate::corpus::Node::parse(
        PathBuf::from(".yidam/corpus/concept/a.yml"),
        "concept/a.yml",
        &*text,
    );
    let _ = read.prose();
    assert_eq!(crate::findings::mask(&text).len(), text.len());
    let _ = crate::claims::claims_in_node(&text, &["description".to_string()]);
    let _ = yidam_core::markers::scan_markers(&text);
}

/// A class definition, `<class>.ont.yml`, read and compiled to its JSON Schema.
///
/// Asserts that the one parse a class file is read by reads what its two parses read (#2743).
pub fn ontology(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let class = crate::corpus::Class::parse("concept.ont.yml", &*text);
    if let Err(apart) = crate::corpus::Class::reads_as_twice(&text) {
        panic!("{apart}");
    }
    if let Ok(contract) = class.contract() {
        let _ = yidam_core::ontology::compile_class_schema(&contract);
    }
}

/// A query, and the `where` a `retrieve` takes, as an MCP client sends them.
///
/// Asserts that a parsed query has one more step than it has hops, which `Query::ends` indexes
/// by.
pub fn query(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    if let Ok(q) = crate::cmd::query::lang::parse(&text) {
        assert_eq!(q.steps.len(), q.hops.len() + 1);
    }
    let _ = crate::cmd::query::lang::parse_where(&text);
}

/// Any YAML document, through the one reader every file goes through.
///
/// Asserts that a tree written back reads as the same tree. A document holding a `.nan` is
/// not compared, because a NaN is not equal to itself.
pub fn yaml(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let Ok(read) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(&text) else {
        return;
    };
    if read != read.clone() {
        return;
    }
    let Ok(written) = yidam_core::yaml::to_string(&read) else {
        return;
    };
    match yidam_core::yaml::from_str::<yidam_core::yaml::Value>(&written) {
        Ok(again) => assert_eq!(read, again, "written as:\n{written}"),
        Err(e) => panic!("what was written does not read: {e}\n{written}"),
    }
}

/// One member of a zip `catalog fetch` downloaded.
///
/// The member is always `a.txt`: its name is the corpus author's, and the archive is not.
/// Asserts that a member reported as unpacked is on disk at the size reported.
pub fn zip_member(data: &[u8]) {
    let tmp = scratch();
    let (archive, to) = (tmp.path().join("a.zip"), tmp.path().join("out"));
    if let Err(e) = std::fs::write(&archive, data) {
        panic!("writing the archive failed: {e}");
    }
    if let Ok(size) = crate::cmd::catalog::member::unpack(&archive, "a.txt", &to) {
        assert_eq!(std::fs::metadata(&to).map(|m| m.len()).ok(), Some(size));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeds(target: &str) -> Vec<PathBuf> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fuzz/seeds")
            .join(target);
        let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|e| e.unwrap().path())
            .collect();
        out.sort();
        out
    }

    /// Every seed through its target. A crash the weekly run finds is fixed with its input
    /// added here, so this is also where a fixed one is kept fixed.
    #[test]
    fn every_seed_runs_through_its_target() {
        for (name, run) in TARGETS {
            let seeds = seeds(name);
            assert!(!seeds.is_empty(), "`{name}` has no seed");
            for seed in seeds {
                println!("{name}: {}", seed.display());
                run(&std::fs::read(&seed).unwrap());
            }
        }
    }
}
