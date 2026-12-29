//! `yidam migrate` against the corpus it teaches from.
//!
//! Every case runs the real binary over a materialized copy of `examples/streamflow` and
//! then runs the **gate** over the result. That is the property worth holding: a migration
//! is not "the edits I intended" but "a corpus its own checks still accept". The class
//! rename shipped with three defects that every unit test would have passed and the first
//! run against a real corpus caught — a doubled `.yml`, a rebuilt link that had not changed,
//! and the `instance-of` edge every instance carries pointing at a file that had moved.

use crate::common::yidam;
use crate::migrate_reclass::{both_nested_nodes_are_at, with_nested_nodes};
use std::path::Path;

use crate::common;

use common::{repo_root, tracked_under};

pub(crate) struct Corpus {
    dir: tempfile::TempDir,
}

/// The question set `streamflow` carries.
pub(crate) const QUESTIONS: &str = ".yidam/bench/questions.yml";

impl Corpus {
    /// The example without its question set.
    ///
    /// The set is written about the corpus. A migration that removes an edge or a value can
    /// leave a question its nodes no longer support, and `lint` says so (#2654). That would be
    /// a finding in several tests here. The ids are another matter: a migration that moves a
    /// node corrects them (#2670), and the tests of that use [`Self::with_questions`].
    pub(crate) fn new() -> Self {
        Self::staged(false)
    }

    /// The example as it is shipped, question set included.
    pub(crate) fn with_questions() -> Self {
        Self::staged(true)
    }

    fn staged(with_questions: bool) -> Self {
        let root = repo_root();
        let dir = tempfile::tempdir().unwrap();
        let prefix = "examples/streamflow/";
        let files = tracked_under(&root, prefix);
        assert!(!files.is_empty(), "no tracked files under {prefix}");
        for tracked in &files {
            let rel = tracked.strip_prefix(prefix).unwrap();
            // By its file name: naming the directory here would credit `bench` in the coverage
            // matrix to every test that stages this corpus.
            if rel.ends_with("/questions.yml") && !with_questions {
                continue;
            }
            let to = dir.path().join(rel);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(root.join(tracked), &to).unwrap();
        }
        let me = Self { dir };
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "t@t.test"],
            vec!["config", "user.name", "T"],
            vec!["add", "-A"],
            vec!["commit", "-q", "-m", "genesis: the example corpus"],
        ] {
            me.git(&args);
        }
        // The premise every assertion below rests on.
        assert!(
            me.gate_is_clean(),
            "the example corpus does not start clean"
        );
        me
    }

    pub(crate) fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Every file a migration wrote under `.yidam/` that no commit holds.
    fn untracked(&self) -> Vec<String> {
        let args = ["ls-files", "--others", "--exclude-standard", ".yidam"];
        let listed = common::git::out(self.path(), &args);
        listed.lines().map(str::to_string).collect()
    }

    pub(crate) fn git(&self, args: &[&str]) {
        common::git::git(self.path(), args);
    }

    pub(crate) fn run(&self, args: &[&str]) -> (bool, String) {
        let out = yidam()
            .current_dir(self.path())
            .args(args)
            .output()
            .unwrap();
        let mut text = String::from_utf8_lossy(&out.stdout).to_string();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (out.status.success(), text)
    }

    /// `lint` empty at every severity **and** `graph-check` clean — the standard the
    /// example corpus is held to elsewhere, applied to the corpus a migration produced.
    #[must_use]
    pub(crate) fn gate_is_clean(&self) -> bool {
        let (_, lint) = self.run(&["lint", "--warn"]);
        let (graph_ok, _) = self.run(&["graph-check"]);
        lint.contains("lint: 0 finding(s)") && graph_ok
    }

    /// `graph-check` clean and `lint` reporting exactly `findings` — for an operation whose own
    /// request leaves something advisory behind, such as a node whose last inbound link went.
    pub(crate) fn gate_reports_only(&self, findings: &[&str]) {
        let (ok, lint) = self.run(&["lint", "--warn"]);
        let (graph_ok, graph) = self.run(&["graph-check"]);
        assert!(ok && graph_ok, "{lint}{graph}");
        let total = format!("lint: {} finding(s)", findings.len());
        assert!(lint.contains(&total), "{lint}");
        for finding in findings {
            assert!(lint.contains(finding), "{finding} in {lint}");
        }
    }

    pub(crate) fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.path().join(rel)).unwrap_or_default()
    }

    pub(crate) fn dirty(&self) -> bool {
        !common::git::out(self.path(), &["status", "--porcelain"]).is_empty()
    }
}

// ── property rename ───────────────────────────────────────────────────────────

#[test]
fn a_property_rename_moves_the_declaration_and_every_instance() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "property", "gage", "parameter", "parameter_code"]);
    assert!(ok, "{out}");

    assert!(c
        .read(".yidam/corpus/gage.ont.yml")
        .contains("name: parameter_code"));
    for instance in ["canyon-outlet", "valley-bridge"] {
        let text = c.read(&format!(".yidam/corpus/gage/{instance}.yml"));
        assert!(
            text.contains("parameter_code:"),
            "{instance} kept the old key"
        );
        assert!(
            !text.contains("\n  parameter:"),
            "{instance} carries both names"
        );
    }
    assert!(c.gate_is_clean(), "the migration left the corpus failing");
}

/// The class and the instances have to move together. Renaming only the declaration is the
/// hand-edit this command exists to replace, and it produces `undeclared-property` on every
/// instance at once.
#[test]
fn renaming_only_the_declaration_would_have_broken_the_gate() {
    let c = Corpus::new();
    let ont = ".yidam/corpus/gage.ont.yml";
    let text = c
        .read(ont)
        .replace("name: parameter", "name: parameter_code");
    std::fs::write(c.path().join(ont), text).unwrap();
    assert!(
        !c.gate_is_clean(),
        "editing the class alone must break the gate — otherwise this test proves nothing"
    );
}

// ── retype ────────────────────────────────────────────────────────────────────

/// The operation with a wrong answer available. `cubic feet per second` is not a date, and
/// writing it back as one — or as a string, and calling it migrated — would leave the corpus
/// in a state its own gate rejects while reporting success.
#[test]
fn a_retype_with_no_mechanical_conversion_is_refused_and_writes_nothing() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "retype", "gage", "units", "date"]);
    assert!(!ok, "a refused migration must exit nonzero:\n{out}");
    assert!(out.contains("no mechanical conversion"), "{out}");
    assert!(out.contains("nothing was written"), "{out}");
    assert!(!c.dirty(), "a blocked migration touched the tree");
    assert!(c.gate_is_clean());
}

#[test]
fn a_retype_every_value_satisfies_is_performed() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "retype", "gage", "units", "text"]);
    assert!(ok, "{out}");
    assert!(c.read(".yidam/corpus/gage.ont.yml").contains("type: text"));
    assert!(c.gate_is_clean());
}

/// The refusal must use the gate's own predicate. A migration that disagreed with
/// `property-type` about what a valid value is would be a migration into a broken build —
/// so a type the *checks* accept is a type the migration performs.
#[test]
fn the_refusal_agrees_with_the_check_that_gates() {
    let c = Corpus::new();
    // `claim` accepts the three tokens and nothing else; `claim_tag: inference` satisfies
    // it, so retyping the field that already holds one is allowed…
    let (ok, _) = c.run(&["migrate", "retype", "gage", "claim_tag", "string"]);
    assert!(ok, "a claim token is a valid string");

    // …and it costs the corpus the count, which `claim-property-undeclared` is what says so.
    // The value is still `inference` and nothing reads it as a claim any more, because the
    // class no longer types the field `claim`. The finding is `Info`, so the gate is still
    // clean — the migration is allowed, and the consequence is not silent. (#1069)
    let (gate_ok, out) = c.run(&["lint"]);
    assert!(gate_ok, "an Info finding must not gate:\n{out}");
    let (_, warned) = c.run(&["lint", "--warn"]);
    assert!(
        warned.contains("claim-property-undeclared"),
        "retyping away from `claim` stopped the counting and nothing said so:\n{warned}"
    );

    // …and back again, because it is still one of the three tokens.
    let (ok, _) = c.run(&["migrate", "retype", "gage", "claim_tag", "claim"]);
    assert!(ok);
    // The declaration is back, so the finding is gone: it was reporting the gap and not the
    // value, and the value never moved.
    assert!(c.gate_is_clean());
}

/// #1044: the retype that was refused for asking an author to do it by hand first.
///
/// A `number` is an unquoted YAML number, so `reach.length_km: 24` retyped to `string` makes
/// every instance a `property-type` violation — and back the other way, `"24"` retyped to
/// `number` did too. Both of `property-type`'s messages name their own repair, *quote it* and
/// *unquote it*, and this carries them out on the instances.
///
/// Run as a round trip because requoting is reversible: the two corpus files must come back
/// byte for byte, which no assertion on one direction alone can say.
#[test]
fn a_retype_across_the_quoting_boundary_requotes_every_instance() {
    let c = Corpus::new();
    let instances = [
        (".yidam/corpus/reach/lower-canyon.yml", "24"),
        (".yidam/corpus/reach/tailwater.yml", "6"),
    ];
    let before: Vec<String> = instances.iter().map(|(f, _)| c.read(f)).collect();

    let (ok, out) = c.run(&["migrate", "retype", "reach", "length_km", "string"]);
    assert!(ok, "{out}");
    assert!(c
        .read(".yidam/corpus/reach.ont.yml")
        .contains("type: string"));
    for (file, n) in instances {
        let text = c.read(file);
        assert!(
            text.contains(&format!("length_km: \"{n}\"")),
            "{file} kept a bare number under a `string` declaration:\n{text}"
        );
    }
    assert!(
        c.gate_is_clean(),
        "a performed retype left the corpus failing its own gate"
    );

    let (ok, out) = c.run(&["migrate", "retype", "reach", "length_km", "number"]);
    assert!(ok, "{out}");
    assert!(c
        .read(".yidam/corpus/reach.ont.yml")
        .contains("type: number"));
    for ((file, _), original) in instances.iter().zip(&before) {
        assert_eq!(&c.read(file), original, "{file} did not come back");
    }
    assert!(c.gate_is_clean());
}

/// The refusal #1044 asked to keep, and it is not the quoting that decides it.
///
/// `"00060"` unquoted is still text to YAML — the leading zero disqualifies it — so dropping
/// the quotes would leave `property-type` reporting the instance it reported before. The
/// candidate is parsed and put back through the gate's predicate, which is how a value that
/// looks like a number and is not stays a refusal.
#[test]
fn a_value_that_only_looks_numeric_is_refused_by_name() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "retype", "gage", "parameter", "number"]);
    assert!(!ok, "{out}");
    assert!(out.contains("no mechanical conversion"), "{out}");
    // The refusal names the instance and what was tried, because `property-type` on its own
    // would tell the author to unquote a value the migration has just declined to unquote.
    assert!(out.contains("canyon-outlet.yml"), "{out}");
    assert!(out.contains("unquoting it gives `00060`"), "{out}");
    assert!(out.contains("nothing was written"), "{out}");
    assert!(!c.dirty(), "a blocked retype touched the tree");
    assert!(c.gate_is_clean());
}

/// And the case the issue names: prose that mentions no number at all.
#[test]
fn prose_under_a_string_is_not_unquoted_into_a_number() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "retype", "reach", "regulated", "number"]);
    assert!(!ok, "{out}");
    assert!(out.contains("no mechanical conversion"), "{out}");
    assert!(!c.dirty());
}

/// RFC-0044: a `values:` set binds on `string` and is carried on any other type, so a retype
/// into `string` is where it starts to bind. `reach.regulated` holds
/// `"yes — discharge set by outlet works"` — prose in a token field, the issue's own shape —
/// and a retype that admitted it against `[yes, no]` would be a migration into a red build.
#[test]
fn a_retype_into_a_string_with_a_declared_set_is_held_to_the_set() {
    let c = Corpus::new();
    let ont = ".yidam/corpus/reach.ont.yml";
    let text = c.read(ont).replace(
        "  - name: regulated\n    type: string\n",
        "  - name: regulated\n    type: flow-control\n    values: [yes, no]\n",
    );
    assert!(
        text.contains("flow-control"),
        "the fixture drifted:\n{text}"
    );
    std::fs::write(c.path().join(ont), text).unwrap();
    c.git(&[
        "commit",
        "-qam",
        "migrate: regulated is a coined type with a set it does not bind",
    ]);
    // The premise: on a coined type the set is carried and ignored, so no value is reported.
    // The one finding is the type itself, which nothing reads (#1391), and it does not gate.
    let (lint_ok, lint) = c.run(&["lint"]);
    assert!(lint_ok, "a set on a coined type must not bind:\n{lint}");
    assert!(lint.contains("1 finding(s)"), "{lint}");
    assert!(
        lint.contains("`regulated` is declared `type: flow-control`"),
        "{lint}"
    );
    assert!(c.run(&["graph-check"]).0, "graph-check");

    let (ok, out) = c.run(&["migrate", "retype", "reach", "regulated", "string"]);
    assert!(
        !ok,
        "a retype into a set the instances contradict must refuse:\n{out}"
    );
    for instance in ["lower-canyon", "tailwater"] {
        assert!(
            out.contains(instance),
            "{instance} is outside the set and unnamed:\n{out}"
        );
    }
    assert!(out.contains("widen `values:`"), "{out}");
    assert!(out.contains("nothing was written"), "{out}");
    assert!(!c.dirty(), "a blocked retype touched the tree");
    // The gate is as the premise left it: the one finding on the still-coined type.
    let (lint_ok, after) = c.run(&["lint"]);
    assert!(lint_ok && after.contains("1 finding(s)"), "{after}");
}

// ── value rename ──────────────────────────────────────────────────────────────

/// Give `gage.units` the closed set its two instances already agree on, committed, so the
/// corpus starts clean under RFC-0044 and every assertion below is about the rename.
fn with_units_set(c: &Corpus, declaration: &str) {
    let ont = ".yidam/corpus/gage.ont.yml";
    let text = c.read(ont).replace(
        "  - name: units\n    type: string\n",
        &format!("  - name: units\n    type: string\n{declaration}"),
    );
    assert!(text.contains("values:"), "the fixture drifted:\n{text}");
    std::fs::write(c.path().join(ont), text).unwrap();
    c.git(&["commit", "-qam", "migrate: units declares its set"]);
    assert!(
        c.gate_is_clean(),
        "the declared set must match the instances"
    );
}

/// #1120: a value of a closed set is renamed on the declaration and on every instance holding
/// it, as one event — the set is closed, so neither half can go first.
#[test]
fn a_value_rename_rewrites_the_declaration_and_every_instance_holding_it() {
    let c = Corpus::new();
    with_units_set(
        &c,
        "    values: [cubic feet per second, cubic metres per second]\n",
    );

    let (ok, out) = c.run(&[
        "migrate",
        "value",
        "gage",
        "units",
        "cubic feet per second",
        "cfs",
    ]);
    assert!(ok, "{out}");
    assert!(
        out.contains("3 edit(s) across 3 file(s)"),
        "one declaration item and two instances:\n{out}"
    );
    let ont = c.read(".yidam/corpus/gage.ont.yml");
    assert!(
        ont.contains("values: [cfs, cubic metres per second]"),
        "the other item stays:\n{ont}"
    );
    for instance in ["valley-bridge", "canyon-outlet"] {
        let text = c.read(&format!(".yidam/corpus/gage/{instance}.yml"));
        assert!(text.contains("  units: cfs\n"), "{instance}:\n{text}");
    }
    assert!(
        c.gate_is_clean(),
        "the rename left the corpus outside its own set"
    );

    let dir = c.path().join(".yidam/migrations");
    let record = std::fs::read_dir(&dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(&record).unwrap();
    assert!(text.contains("operation: value-rename"), "{text}");
}

/// The block spelling of the same list, with the item quoted: the quotes are kept, and a
/// new value YAML would read as something other than a string is quoted on its own account.
#[test]
fn a_value_rename_keeps_the_quoting_of_a_block_list_item() {
    let c = Corpus::new();
    with_units_set(&c, "    values:\n      - \"cubic feet per second\"\n");

    let (ok, out) = c.run(&[
        "migrate",
        "value",
        "gage",
        "units",
        "cubic feet per second",
        "ft3/s",
    ]);
    assert!(ok, "{out}");
    let ont = c.read(".yidam/corpus/gage.ont.yml");
    assert!(ont.contains("      - \"ft3/s\"\n"), "{ont}");
    let text = c.read(".yidam/corpus/gage/valley-bridge.yml");
    assert!(text.contains("  units: ft3/s\n"), "{text}");
    assert!(c.gate_is_clean());

    // `24` bare would parse as a number and leave the set it was renamed into.
    let (ok, out) = c.run(&["migrate", "value", "gage", "units", "ft3/s", "24"]);
    assert!(ok, "{out}");
    let ont = c.read(".yidam/corpus/gage.ont.yml");
    assert!(ont.contains("      - \"24\"\n"), "{ont}");
    let text = c.read(".yidam/corpus/gage/valley-bridge.yml");
    assert!(text.contains("  units: \"24\"\n"), "{text}");
    assert!(c.gate_is_clean());
}

/// #2870: the value typed is the value read back, from the class file, the instances and both
/// records, whatever it holds, and it can be renamed again.
#[test]
fn a_value_yaml_would_misread_is_written_so_that_it_reads_back() {
    for declared in [
        "    values: [cubic feet per second, cubic metres per second]\n",
        "    values:\n      - cubic feet per second\n      - cubic metres per second\n",
    ] {
        renames_through_awkward_values(declared);
    }
}

fn renames_through_awkward_values(declared: &str) {
    use yidam_core::yaml::Value;
    let parsed = |c: &Corpus, file: &str| -> Value {
        let text = c.read(file);
        yidam_core::yaml::from_str(&text).unwrap_or_else(|e| panic!("{file}: {e}\n{text}"))
    };
    let c = Corpus::new();
    with_units_set(&c, declared);
    let mut from = "cubic feet per second";
    for to in [
        "a\\q: b",
        "C:\\temp: x",
        "say \"so\": c\\d",
        "one\ntwo: \"3\"",
        " led and trailed ",
        "yes",
        "1.0",
        "null",
        "~",
    ] {
        let before = c.untracked();
        let (ok, out) = c.run(&["migrate", "value", "gage", "units", from, to]);
        assert!(ok, "{to:?}: {out}");
        // #2936: the value typed may hold a line break, and the line that names it does not.
        let shown = |v: &str| v.replace('\n', "\\n");
        let says = format!(
            "Migrated `gage.units`: `{}` → `{}`\n3 edit(s)",
            shown(from),
            shown(to)
        );
        assert!(out.contains(&says), "{to:?}: {out}");
        let edits = out
            .lines()
            .filter(|l| l.starts_with("  .yidam/") && l.contains(" → "));
        assert_eq!(edits.count(), 3, "{to:?}: {out}");
        let class = parsed(&c, ".yidam/corpus/gage.ont.yml");
        let units = class["properties"].as_sequence().unwrap().iter();
        let units = units.filter(|p| p["name"].as_str() == Some("units"));
        let set: Vec<_> = units
            .flat_map(|p| p["values"].as_sequence().unwrap())
            .collect();
        assert_eq!(set[0].as_str(), Some(to));
        assert_eq!(set[1].as_str(), Some("cubic metres per second"));
        let node = parsed(&c, ".yidam/corpus/gage/valley-bridge.yml");
        assert_eq!(node["properties"]["units"].as_str(), Some(to));

        let records: Vec<_> = c
            .untracked()
            .into_iter()
            .filter(|f| !before.contains(f))
            .collect();
        assert_eq!(records.len(), 2, "{records:?}");
        for file in records {
            let record = parsed(&c, &file);
            let keys: &[&str] = match file.contains("/decisions/") {
                true => &["summary", "decision"],
                false => &["summary"],
            };
            for key in keys {
                let said = record[*key].as_str().unwrap();
                assert!(said.contains(&format!("`{to}`")), "{file} {key}: {said:?}");
            }
        }
        let subject = out
            .lines()
            .find_map(|l| l.strip_prefix("commit: "))
            .unwrap();
        assert!(subject.ends_with("file(s))"), "{subject}");
        assert!(c.gate_is_clean(), "{to:?}");
        from = to;
    }
}

/// A value written with an anchor or a tag is more than the value, on the declaration or on an
/// instance. The rename is refused and nothing is written.
#[test]
fn a_value_written_with_an_anchor_or_a_tag_is_refused() {
    let old = "cubic feet per second";
    let rename = ["migrate", "value", "gage", "units", old, "cfs"];
    for written in [format!("&u {old}"), format!("!!str {old}")] {
        let declared = Corpus::new();
        with_units_set(&declared, &format!("    values:\n      - {written}\n"));
        let held = Corpus::new();
        with_units_set(&held, &format!("    values: [{old}]\n"));
        let node = ".yidam/corpus/gage/valley-bridge.yml";
        let text = held
            .read(node)
            .replace(&format!("units: {old}"), &format!("units: {written}"));
        assert!(text.contains(&written), "the fixture drifted:\n{text}");
        std::fs::write(held.path().join(node), text).unwrap();
        held.git(&["commit", "-qam", "migrate: a value written another way"]);
        for c in [declared, held] {
            assert!(c.gate_is_clean(), "{written}");
            let (ok, out) = c.run(&rename);
            assert!(!ok && out.contains("cannot rewrite"), "{written}: {out}");
            assert!(!c.dirty(), "{written}");
        }
    }
}

/// #3094: a comment after a tab is a comment, as the parser reads it, so the value beside one is
/// renamed and the comment stays where it was. It was read as part of the value, and refused.
#[test]
fn a_value_rename_leaves_a_comment_after_a_tab_where_it_was() {
    let old = "cubic feet per second";
    for (written, after) in [
        (format!("{old}\t# note"), "cfs\t# note"),
        (format!("\"{old}\"\t# \"note\""), "\"cfs\"\t# \"note\""),
    ] {
        let c = Corpus::new();
        with_units_set(&c, &format!("    values:\n      - {written}\n"));
        let node = ".yidam/corpus/gage/valley-bridge.yml";
        let text = c
            .read(node)
            .replace(&format!("units: {old}"), &format!("units: {written}"));
        std::fs::write(c.path().join(node), text).unwrap();
        c.git(&[
            "commit",
            "-qam",
            "migrate: a value with a comment beside it",
        ]);
        assert!(c.gate_is_clean(), "{written}");
        let (ok, out) = c.run(&["migrate", "value", "gage", "units", old, "cfs"]);
        assert!(ok, "{written}: {out}");
        let ont = c.read(".yidam/corpus/gage.ont.yml");
        assert!(ont.contains(&format!("      - {after}\n")), "{ont}");
        let text = c.read(node);
        assert!(text.contains(&format!("  units: {after}\n")), "{text}");
        assert!(c.gate_is_clean(), "{written}");
    }
}

/// #3094: a quoted value ends at its closing quote, so one that holds ` #` is a value like any
/// other, in either spelling of the declared list and on the instance. The reader cut it at the
/// `#`, and the rename was refused as written "in a form this cannot rewrite in place".
#[test]
fn a_value_holding_a_hash_inside_its_quotes_is_renamed() {
    for declared in [
        "    values: [\"ft #3\", cubic feet per second] # the set\n",
        "    values:\n      - \"ft #3\" # the old unit\n      - cubic feet per second\n",
        "    values:\n      - 'ft #3'\n      - cubic feet per second\n",
    ] {
        let c = Corpus::new();
        with_units_set(&c, declared);
        let node = ".yidam/corpus/gage/valley-bridge.yml";
        let text = c.read(node).replace(
            "units: cubic feet per second",
            "units: \"ft #3\" # as published",
        );
        assert!(text.contains("ft #3"), "the fixture drifted:\n{text}");
        std::fs::write(c.path().join(node), text).unwrap();
        c.git(&["commit", "-qam", "migrate: a unit with a hash in it"]);
        assert!(c.gate_is_clean(), "{declared}");

        let (ok, out) = c.run(&["migrate", "value", "gage", "units", "ft #3", "cfs"]);
        assert!(ok, "{declared}: {out}");
        assert!(out.contains("2 edit(s) across 2 file(s)"), "{out}");
        let ont = c.read(".yidam/corpus/gage.ont.yml");
        assert!(!ont.contains("ft #3") && ont.contains("cfs"), "{ont}");
        assert!(
            c.read(node).contains("  units: \"cfs\" # as published\n"),
            "{}",
            c.read(node)
        );
        assert!(c.gate_is_clean(), "{declared}");
    }
}

/// #3094: `class:gage` is one string, since a colon makes a key only before a blank. A class
/// rename read it as the class file's `class:` and rewrote a declared value no one asked it to.
#[test]
fn a_class_rename_leaves_a_string_that_only_looks_like_a_pair() {
    let c = Corpus::new();
    with_units_set(
        &c,
        "    values:\n      - cubic feet per second\n      - class:gage\n      - target:gage\n",
    );
    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok, "{out}");
    let ont = c.read(".yidam/corpus/station.ont.yml");
    assert!(ont.starts_with("class: station\n"), "{ont}");
    assert!(
        ont.contains("      - class:gage\n      - target:gage\n"),
        "{ont}"
    );
    assert!(c.gate_is_clean());
}

/// #3094: what `rename` says the moved node's `moved-from:` line held is what the parser reads
/// there. It reported `"../gage/old` for the first line and `# never moved` for the second.
#[test]
fn rename_reads_the_moved_from_line_it_replaces_as_the_parser_does() {
    for (line, held) in [
        (
            "moved-from: \"../gage/old #2.yml\" # moved twice",
            "../gage/old #2.yml",
        ),
        ("moved-from: # never moved", ""),
    ] {
        let c = Corpus::new();
        let node = ".yidam/corpus/gage/valley-bridge.yml";
        std::fs::write(c.path().join(node), format!("{}{line}\n", c.read(node))).unwrap();
        c.git(&[
            "commit",
            "-qam",
            "migrate: a node that says where it came from",
        ]);
        let (ok, out) = c.run(&[
            "rename",
            "--dry-run",
            "--format",
            "json",
            "gage/valley-bridge",
            "gage/valley",
        ]);
        assert!(ok, "{out}");
        let report: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(report["moved_from"]["from"], held, "{line}: {out}");
    }
}

/// The refusals, each of which leaves the tree as it found it: no set, a value outside it,
/// and a rename onto a value already in it, which would merge two.
#[test]
fn a_value_rename_outside_the_declared_set_is_refused() {
    let c = Corpus::new();
    let (ok, out) = c.run(&[
        "migrate",
        "value",
        "gage",
        "units",
        "cubic feet per second",
        "cfs",
    ]);
    assert!(!ok, "{out}");
    assert!(out.contains("declares no `values:`"), "{out}");
    assert!(!c.dirty());

    with_units_set(
        &c,
        "    values: [cubic feet per second, cubic metres per second]\n",
    );
    let cases: [(&[&str], &str); 4] = [
        (
            &["migrate", "value", "gage", "units", "cfs", "cumecs"],
            "declares no value `cfs`",
        ),
        (
            &[
                "migrate",
                "value",
                "gage",
                "units",
                "cubic feet per second",
                "cubic metres per second",
            ],
            "would merge two values",
        ),
        (
            &["migrate", "value", "gage", "nonesuch", "a", "b"],
            "declares no property",
        ),
        (
            &[
                "migrate",
                "value",
                "gage",
                "units",
                "cubic feet per second",
                "cubic feet per second",
            ],
            "the same",
        ),
    ];
    for (args, why) in cases {
        let (ok, out) = c.run(args);
        assert!(!ok, "{args:?} should be refused:\n{out}");
        assert!(out.contains("Cannot migrate"), "{args:?}:\n{out}");
        assert!(out.contains(why), "{args:?}:\n{out}");
        assert!(!c.dirty(), "{args:?} touched the tree");
    }
}

/// The goal set of `streamflow`, with `rows` added as goals, and committed.
fn with_goals(c: &Corpus, rows: &str) {
    let text = c.read(GOALS) + rows;
    std::fs::write(c.path().join(GOALS), text).unwrap();
    c.git(&["commit", "-qam", "migrate: more goals"]);
}

const GOALS: &str = ".yidam/bench/goals.yml";

/// A goal at any class, which a migration of `gage.units` affects and cannot answer for.
const ANY_CLASS: &str = "
  - {id: any-class, question: q, kind: one-hop, anchored: '*[units=\"cubic feet per second\"]',
     flat: q, expect: [gage/valley-bridge], why: w}
";

/// One string, because the coverage matrix reads the bare name of an example out of a test's
/// strings, and `property` is one.
const RENAME_UNITS: &str = "property gage units unit";

/// What `bench --keyword` says of the anchored arm of `goal`.
fn anchored(c: &Corpus, goal: &str) -> serde_json::Value {
    let (ok, out) = c.run(&["bench", "--keyword", "--format", "json"]);
    assert!(ok, "{out}");
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    let goals = json["goals"].as_array().unwrap();
    let found = goals.iter().find(|g| g["id"] == goal);
    found.unwrap_or_else(|| panic!("no goal {goal}"))["anchored"].clone()
}

/// #2887: a goal's query filters on the property and on the value by their new names, and still
/// passes. One at any class is named and left.
#[test]
fn a_property_and_a_value_rename_reach_a_goals_filter() {
    let c = Corpus::new();
    with_units_set(
        &c,
        "    values: [cubic feet per second, cubic metres per second]\n",
    );
    with_goals(&c, ANY_CLASS);
    let goal = "no-station-publishes-in-metric";
    let was = anchored(&c, goal);
    assert_eq!(was["negative"], "pass", "{was}");

    let mut text = c.read(GOALS);
    for (args, old, new) in [
        (
            ["value", "gage", "units", "cubic metres per second", "m3/s"].as_slice(),
            "gage[units=\"cubic metres per second\"]",
            "gage[units=\"m3/s\"]",
        ),
        (
            &RENAME_UNITS.split(' ').collect::<Vec<_>>(),
            "gage[units=\"m3/s\"]",
            "gage[unit=\"m3/s\"]",
        ),
    ] {
        let args = [&["migrate", "--format", "json"], args].concat();
        let (ok, out) = c.run(&args);
        assert!(ok, "{out}");
        let changed = text.replace(old, new);
        assert_ne!(changed, text);
        assert_eq!(c.read(GOALS), changed, "only that filter changes");
        text = changed;
        assert_eq!(anchored(&c, goal), was);

        let json: serde_json::Value = serde_json::from_str(&out).unwrap();
        let staged = json["to_stage"].as_array().unwrap();
        assert!(staged.iter().any(|p| p == GOALS), "{out}");
        let left = json["unhandled"].as_array().unwrap();
        // The value the last goal asks for is not the one the first migration renames.
        let named = usize::from(args.contains(&"unit"));
        assert_eq!(left.len(), named, "{out}");
        for row in left {
            assert_eq!(row["file"], GOALS);
            assert!(row["text"]
                .as_str()
                .unwrap()
                .starts_with("goal `any-class`: "));
        }
    }
}

/// #2936: a dry run lists the edit to a goal and the goals it leaves, and writes neither.
#[test]
fn a_dry_run_lists_what_it_would_do_to_the_goal_set() {
    let c = Corpus::new();
    with_goals(&c, ANY_CLASS);
    let args: Vec<&str> = ["migrate", "--dry-run"]
        .into_iter()
        .chain(RENAME_UNITS.split(' '))
        .collect();
    let (ok, out) = c.run(&args);
    assert!(ok, "{out}");
    let query = "cubic metres per second";
    let edit = format!("  gage[units=\"{query}\"] → gage[unit=\"{query}\"]");
    let listed = |l: &&str| l.starts_with(&format!("  {GOALS}:")) && l.ends_with(&edit);
    assert_eq!(out.lines().filter(listed).count(), 1, "{out}");
    assert!(out.contains("\n1 goal(s) this affects"), "{out}");
    assert!(out.contains("goal `any-class`: "), "{out}");
    assert!(!c.dirty(), "a dry run wrote");
}

/// #2887: what no rewrite can say again is named, in the text too, and the goals are not touched.
#[test]
fn a_migration_that_strands_a_goal_names_it_and_leaves_it() {
    for (args, goals) in [
        (["remove-property", "gage", "units"].as_slice(), 2),
        (&["retype", "gage", "units", "text"], 2),
        (&["move-property", "gage", "units", "reach", "--keep"], 2),
        (&["move-edge", "gage", "sources-from", "reach"], 2),
    ] {
        let c = Corpus::new();
        with_goals(&c, ANY_CLASS);
        let was = c.read(GOALS);
        let args = [&["migrate"], args].concat();
        let (ok, out) = c.run(&args);
        assert!(ok, "{args:?}: {out}");
        assert_eq!(c.read(GOALS), was, "{args:?}");
        let says = format!("{goals} goal(s) this affects, whose query was NOT rewritten");
        assert!(out.contains(&says), "{args:?}: {out}");
        assert!(out.contains(&format!("{GOALS}:")), "{args:?}: {out}");
        let stage = out.lines().find(|l| l.starts_with("stage: ")).unwrap();
        assert!(!stage.contains(GOALS), "{args:?}: {stage}");

        // The same goals, each a row of the JSON.
        let c = Corpus::new();
        with_goals(&c, ANY_CLASS);
        let (ok, json) = c.run(&[&["migrate", "--format", "json"], &args[1..]].concat());
        assert!(ok, "{args:?}: {json}");
        let json: serde_json::Value = serde_json::from_str(&json).unwrap();
        let rows = json["unhandled"].as_array().unwrap().iter();
        let rows: Vec<_> = rows.filter(|r| r["file"] == GOALS).collect();
        assert_eq!(rows.len(), goals, "{args:?}: {rows:?}");
        for row in rows {
            let (line, text) = (&row["line"], row["text"].as_str().unwrap());
            assert!(text.starts_with("goal `"), "{args:?}: {text}");
            assert!(
                out.contains(&format!("  {GOALS}:{line}  {text}\n")),
                "{args:?}: {out}"
            );
        }
    }
}

/// Goals for the two migrations that no goal of `streamflow` is wrong after.
const MORE_GOALS: &str = "
  - {id: a-list, question: q, kind: one-hop, anchored: 'reach[parameters=x]', flat: q,
     expect: [reach/tailwater], why: w}
  - {id: any-landing, question: q, kind: one-hop, anchored: 'reach -measured-by-> *', flat: q,
     expect: [gage/canyon-outlet], why: w}
  - {id: at-a-weir, question: q, kind: one-hop, anchored: weir, flat: q,
     expect: [reach/tailwater], why: w}
  - {id: to-a-weir, question: q, kind: one-hop, anchored: '* -held-by-> weir', flat: q,
     expect: [reach/tailwater], why: w}
  - {id: to-anything, question: q, kind: one-hop, anchored: '* -held-by-> *', flat: q,
     expect: [reach/tailwater], why: w}
  - {id: at-a-flume, question: q, kind: one-hop, anchored: flume, flat: q,
     expect: [reach/tailwater], why: w}
";

/// #2931: a hop with no edge, a filter with no property, and a step whose instances are not the
/// ones they were. Each goal is named with its reason, in the text and as a row of the JSON.
#[test]
fn a_migration_that_restructures_names_each_goal_it_strands() {
    let hops = [
        "gage-for-the-regulated-reach",
        "concepts-computed-from-the-regulated-record",
        "reaches-behind-the-low-flow-statistic",
    ];
    let cases: [(&str, &[&str], &str); 9] = [
        (
            "remove-edge reach measured-by",
            &[&hops[..], &["any-landing"]].concat(),
            "` follows `measured-by`, which was removed from `reach`",
        ),
        (
            "remove-edge reach measured-by --target gage",
            &[&hops[..], &["any-landing"]].concat(),
            "which was removed from `reach` where it targets `gage`",
        ),
        // A `*` still reads the links, which stay.
        (
            "edge reach measured-by concept",
            &hops,
            "which now targets `concept` from `reach`, and not `gage`",
        ),
        (
            "promote reach parameters reading --name-from code",
            &["a-list"],
            "`reach[parameters=x]` filters on `reach.parameters`, which became `reading` nodes",
        ),
        (
            "split reach canyon lower-canyon",
            &[&hops[..], &["a-list", "any-landing"]].concat(),
            "a step at `reach`, which no longer has the 1 instance(s) that are now `canyon`",
        ),
        (
            "merge station gage",
            &["at-the-merged-class"],
            "a step at `station`, which was merged into `gage`",
        ),
        (
            "merge station gage",
            &[
                &hops[..],
                &[
                    "the-units-discharge-is-published-in",
                    "no-station-publishes-in-metric",
                ],
            ]
            .concat(),
            "a step at `gage`, which now has the 1 instance(s) of `station` too",
        ),
        // #3023: a step at it, and a hop that ends at it. A `*` answers as it did.
        (
            "retire weir",
            &["at-a-weir", "to-a-weir"],
            "a step at `weir`, which was retired",
        ),
        (
            "retire weir flume",
            &["at-a-flume"],
            "a step at `flume`, which was retired",
        ),
    ];
    for (args, goals, why) in cases {
        for json in [false, true] {
            let c = Corpus::new();
            to_strand(&c);
            let query = |text: &str| -> Vec<String> {
                let lines = text.lines().filter(|l| l.contains("anchored: "));
                lines.map(String::from).collect()
            };
            let was = query(&c.read(GOALS));
            let mut run = vec!["migrate"];
            if json {
                run.extend(["--format", "json"]);
            }
            run.extend(args.split(' '));
            let (ok, out) = c.run(&run);
            assert!(ok, "{args}: {out}");
            assert_eq!(query(&c.read(GOALS)), was, "{args}: no query changes");
            let rows: Vec<String> = match json {
                false => {
                    let says = "goal(s) this affects, whose query was NOT rewritten";
                    assert!(out.contains(says), "{args}: {out}");
                    let at =
                        |l: &&str| l.starts_with(&format!("  {GOALS}:")) && l.contains("goal `");
                    out.lines().filter(at).map(String::from).collect()
                }
                true => {
                    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
                    let rows = json["unhandled"].as_array().unwrap().iter();
                    rows.filter(|r| r["file"] == GOALS)
                        .map(|r| r["text"].as_str().unwrap().to_string())
                        .collect()
                }
            };
            let named = rows.iter().filter(|r| r.contains(why)).count();
            assert_eq!(named, goals.len(), "{args}: {rows:#?}");
            for goal in goals {
                let one = |r: &&String| r.contains(&format!("goal `{goal}`: ")) && r.contains(why);
                assert_eq!(
                    rows.iter().filter(one).count(),
                    1,
                    "{args}: {goal}: {rows:#?}"
                );
            }
            if !args.starts_with("merge") && args != "retire weir flume" {
                assert_eq!(rows.len(), goals.len(), "{args}: {rows:#?}");
            }
        }
    }
}

/// `streamflow` with a list on a reach to promote, a class like `gage` to merge into it, two
/// classes with no instance to retire, and the goals that name them.
fn to_strand(c: &Corpus) {
    let corpus = c.path().join(".yidam/corpus");
    let edit = |file: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(corpus.join(file)).unwrap();
        assert!(text.contains(from), "{file}: {from}");
        std::fs::write(corpus.join(file), text.replacen(from, to, 1)).unwrap();
    };
    edit(
        "reach.ont.yml",
        "properties:\n",
        "properties:\n  - name: parameters\n    type: list\n    description: What it carries.\n",
    );
    edit(
        "reach/tailwater.yml",
        "properties:\n",
        "properties:\n  parameters:\n    - code: x\n",
    );
    for class in ["weir", "flume"] {
        let text = format!("class: {class}\nlabel: A {class}\ndescription: None is known yet.\n");
        std::fs::write(corpus.join(format!("{class}.ont.yml")), text).unwrap();
    }
    edit(
        "reach.ont.yml",
        "edges:\n",
        "edges:\n  - relationship: held-by\n    target: weir\n    direction: out\n",
    );
    let gage = std::fs::read_to_string(corpus.join("gage.ont.yml")).unwrap();
    let station = gage.replacen("class: gage", "class: station", 1);
    std::fs::write(corpus.join("station.ont.yml"), station).unwrap();
    std::fs::create_dir(corpus.join("station")).unwrap();
    std::fs::write(
        corpus.join("station/old-weir.yml"),
        "class: station\nlabel: Old weir\nproperties:\n  units: cubic feet per second\n",
    )
    .unwrap();
    c.git(&["add", "-A"]);
    let merged = "  - {id: at-the-merged-class, question: q, kind: one-hop, anchored: station, \
                  flat: q,\n     expect: [station/old-weir], why: w}\n";
    with_goals(c, &format!("{MORE_GOALS}{merged}"));
}

/// A split reads both sets under `bench/`. One that does not read is named once, and beside the
/// goals of the one that does.
#[test]
fn a_split_names_a_set_that_does_not_read_apart_from_the_goals() {
    let broken = |file: &str| {
        let c = Corpus::with_questions();
        let text = c.read(file).replace("version: 1\n", "version: 9\n");
        std::fs::write(c.path().join(file), text).unwrap();
        let (ok, out) = c.run(&["migrate", "split", "reach", "canyon", "lower-canyon"]);
        assert!(ok, "{out}");
        out
    };
    let out = broken(QUESTIONS);
    assert_eq!(
        out.matches("question set cannot be read").count(),
        1,
        "{out}"
    );
    assert!(out.contains("\n3 goal(s) this affects"), "{out}");
    let out = broken(GOALS);
    assert_eq!(out.matches("goal set cannot be read").count(), 1, "{out}");
    assert!(!out.contains("goal(s) this affects"), "{out}");
}

// ── class rename ──────────────────────────────────────────────────────────────

/// The operation with the most ways to be subtly wrong, and all three of them were.
#[test]
fn a_class_rename_leaves_the_corpus_passing_its_own_gate() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok, "{out}");

    assert!(c.path().join(".yidam/corpus/station.ont.yml").is_file());
    assert!(!c.path().join(".yidam/corpus/gage.ont.yml").exists());
    assert!(c
        .path()
        .join(".yidam/corpus/station/canyon-outlet.yml")
        .is_file());
    // The doubled extension that produced `canyon-outlet.yml.yml`.
    assert!(
        !c.path()
            .join(".yidam/corpus/station/canyon-outlet.yml.yml")
            .exists(),
        "the move appended a second .yml"
    );
    // The empty directory left behind reads as a class with no instances.
    assert!(!c.path().join(".yidam/corpus/gage").exists());
    assert!(c.gate_is_clean(), "{out}");
}

/// #3046: each went to `place/weir.yml`, and the first was lost.
#[test]
fn a_class_rename_keeps_a_nested_nodes_path_below_the_class() {
    let c = Corpus::new();
    with_nested_nodes(&c);
    let (ok, out) = c.run(&["migrate", "class", "site", "place"]);
    assert!(ok, "{out}");
    both_nested_nodes_are_at(&c, "place");
}

/// A question cites a node by id, and a class rename changes the id (#2670). Each citation
/// follows its node, the plan lists each, and no other byte of the set changes.
#[test]
fn a_class_rename_follows_its_nodes_into_the_question_set() {
    let c = Corpus::with_questions();
    let before = c.read(QUESTIONS);
    let cited = before.matches("- gage/").count();
    assert!(cited > 0);
    let named = format!("  {QUESTIONS}:");

    let (ok, plan) = c.run(&["migrate", "--dry-run", "class", "gage", "station"]);
    assert!(ok, "{plan}");
    assert_eq!(plan.matches(&named).count(), cited, "{plan}");
    let edit = |l: &&str| l.starts_with("  .yidam/") && l.contains(" → ");
    let listed = plan.lines().filter(edit).count();
    assert!(
        plan.contains(&format!("\n{listed} edit(s) across")),
        "{plan}"
    );
    assert_eq!(c.read(QUESTIONS), before, "a dry run wrote");

    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok, "{out}");
    assert_eq!(
        c.read(QUESTIONS),
        before.replace("- gage/", "- station/"),
        "{out}"
    );
    let record = c.read(".yidam/migrations/class-rename-class-gage-station.yml");
    assert!(record.contains(QUESTIONS), "{record}");
    assert!(c.gate_is_clean(), "{}", c.run(&["lint", "--warn"]).1);
}

/// A set that does not read is not a reason to refuse the migration, and is not passed over.
#[test]
fn a_question_set_that_does_not_read_is_left_alone_and_named() {
    let c = Corpus::with_questions();
    let broken = c.read(QUESTIONS).replace("version: 1\n", "version: 9\n");
    std::fs::write(c.path().join(QUESTIONS), &broken).unwrap();
    for args in [
        &["migrate", "class", "gage", "station"][..],
        &["migrate", "split", "reach", "canyon", "lower-canyon"],
        &["rename", "reach/tailwater", "reach/below-the-dam"],
    ] {
        let (ok, out) = c.run(args);
        assert!(ok, "{out}");
        assert!(out.contains("question set cannot be read"), "{out}");
        assert!(out.contains(&format!("  {QUESTIONS}:1  ")), "{out}");
        assert!(out.contains("declares version 9"), "{out}");
        assert!(!out.contains("prose reference(s)"), "{out}");
        assert_eq!(c.read(QUESTIONS), broken);
    }
}

/// A citation no line edit can reach stops the migration before anything is written.
#[test]
fn a_citation_that_cannot_be_rewritten_refuses_the_migration() {
    let c = Corpus::with_questions();
    let escaped =
        c.read(QUESTIONS)
            .replacen("- gage/canyon-outlet", "- \"gage\\/canyon-outlet\"", 1);
    std::fs::write(c.path().join(QUESTIONS), &escaped).unwrap();
    c.git(&["commit", "-qam", "sketch: an escaped id"]);
    for args in [
        &["migrate", "class", "gage", "station"][..],
        &["migrate", "split", "gage", "station", "canyon-outlet"],
        &["rename", "gage/canyon-outlet", "gage/outlet"],
    ] {
        let (ok, out) = c.run(args);
        assert!(!ok, "{out}");
        assert!(out.contains("in a form this cannot rewrite"), "{out}");
        assert!(!c.dirty(), "a refusal wrote something: {out}");
    }
}

/// Every instance points at its class file. The class file is being renamed with the
/// directory, and missing it left all of them dangling.
#[test]
fn a_class_rename_follows_the_instance_of_edge_to_the_class_file() {
    let c = Corpus::new();
    let (ok, _) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok);
    let text = c.read(".yidam/corpus/station/canyon-outlet.yml");
    assert!(text.contains("../station.ont.yml"), "{text}");
    assert!(!text.contains("../gage.ont.yml"), "{text}");
}

/// A link that leaves the corpus is not affected by a class rename — every instance sits at
/// `<class>/<file>`, so the rename preserves depth. Rebuilding it through `normalize`, which
/// swallows a `..` that escapes the corpus, returned it one level short.
#[test]
fn a_class_rename_does_not_touch_a_link_out_of_the_corpus() {
    let c = Corpus::new();
    let before = c.read(".yidam/corpus/gage/canyon-outlet.yml");
    assert!(
        before.contains("../../catalog/usgs-nwis.md"),
        "the fixture must carry a catalog citation for this test to mean anything"
    );

    let (ok, _) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok);
    assert!(
        c.read(".yidam/corpus/station/canyon-outlet.yml")
            .contains("../../catalog/usgs-nwis.md"),
        "the catalog citation was rewritten and should not have been"
    );
}

/// An edge is declared from both ends. A rename that fixed only its own side would leave
/// the other class naming one that no longer exists.
#[test]
fn a_class_rename_updates_the_edge_declared_at_the_other_end() {
    let c = Corpus::new();
    assert!(c
        .read(".yidam/corpus/reach.ont.yml")
        .contains("target: gage"));
    let (ok, _) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok);
    let reach = c.read(".yidam/corpus/reach.ont.yml");
    assert!(reach.contains("target: station"), "{reach}");
    assert!(!reach.contains("target: gage"), "{reach}");
}

/// Add `entries` to the end of a class file, which in `streamflow` is the end of its `edges:`.
fn with_edges(c: &Corpus, class: &str, entries: &str) {
    let ont = format!(".yidam/corpus/{class}.ont.yml");
    let text = c.read(&ont);
    assert!(
        text.trim_end().ends_with('.'),
        "the fixture drifted:\n{text}"
    );
    std::fs::write(c.path().join(&ont), format!("{text}{entries}")).unwrap();
    c.git(&["commit", "-qam", "migrate: more edges"]);
}

/// #3050: a class may declare an edge at itself, and its instances link by it. The rename
/// passed over the class's own file, so the edge kept the old name and every such link failed
/// `edge-target-class`. `reach` and `concept` each ship with one.
#[test]
fn a_class_rename_renames_an_edge_the_class_declares_at_itself() {
    for class in ["reach", "concept"] {
        let c = Corpus::new();
        let own = format!("    target: {class}\n");
        assert!(c
            .read(&format!(".yidam/corpus/{class}.ont.yml"))
            .contains(&own));
        let (ok, out) = c.run(&["migrate", "class", class, "feature"]);
        assert!(ok, "{out}");
        let ont = c.read(".yidam/corpus/feature.ont.yml");
        assert!(!ont.contains(&own), "{ont}");
        assert!(ont.contains("    target: feature\n"), "{ont}");
        assert!(c.gate_is_clean(), "{class}: {out}");
    }
}

/// #3050: the same where no instance links by the edge, which is the half `lint` says nothing
/// about. The edge's mirror, declared by the same class, names the class too; so does a mirror
/// another class holds, and an edge written as a flow mapping.
#[test]
fn a_class_rename_renames_a_self_edge_no_instance_uses_and_each_mirror() {
    let c = Corpus::new();
    with_edges(
        &c,
        "gage",
        "  - relationship: upstream-of\n    target: gage\n    direction: out\n    description: d.\n  \
         - relationship: upstream-of\n    target: gage\n    direction: in\n  \
         - {relationship: beside, target: gage, direction: out, description: d.}\n",
    );
    with_edges(
        &c,
        "concept",
        "  - relationship: sources-from\n    target: gage\n    direction: in\n",
    );
    assert!(c.gate_is_clean());
    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok, "{out}");
    let ont = c.read(".yidam/corpus/station.ont.yml");
    assert!(!ont.contains("gage"), "{ont}");
    assert_eq!(ont.matches("    target: station\n").count(), 2, "{ont}");
    assert!(ont.contains("target: station, direction: out"), "{ont}");
    let concept = c.read(".yidam/corpus/concept.ont.yml");
    assert!(
        concept.contains("    target: station\n") && !concept.contains("target: gage"),
        "{concept}"
    );
    // Its own `class:` line and the three edges, each named in the plan.
    assert_eq!(out.matches("gage.ont.yml:").count(), 4, "{out}");
    assert!(c.gate_is_clean(), "{out}");
}

/// An edge at the class that is on no line the rename can rewrite is a refusal with nothing
/// written. It would otherwise be left on the old name with nothing said (#3050).
#[test]
fn a_class_rename_refuses_an_edge_it_cannot_rewrite() {
    let c = Corpus::new();
    with_edges(
        &c,
        "gage",
        "  - {relationship: upstream-of,\n     target: gage, direction: out, description: d.}\n",
    );
    assert!(c.gate_is_clean());
    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(!ok, "{out}");
    assert!(
        out.contains("gage.ont.yml: declares 1 edge(s) at `gage`, and 0 of them on a line"),
        "{out}"
    );
    assert!(!c.dirty(), "{out}");
}

/// #3166: a class renamed onto one of its own aliases drops it. It went on declaring its own name
/// as another one, which `alias-declaration-invalid` is an error on. Read as that check reads it,
/// so the case, the punctuation and the entry's form make no difference.
#[test]
fn a_class_rename_onto_the_class_s_own_alias_drops_the_alias() {
    let said = "`station` was an alias of this class and is now its name, so the alias is dropped.";
    for (aliases, left) in [
        ("aliases: [station, meter]\n", "aliases: [meter]\n"),
        (
            "aliases:\n  - meter\n  - name: Station.\n    kind: former\n",
            "aliases:\n  - meter\n",
        ),
        ("aliases: [STATION]\n", ""),
    ] {
        let c = Corpus::new();
        let before = c.read(GAGE_CLASS);
        with_edges(&c, "gage", aliases);
        assert!(c.gate_is_clean());

        let (ok, planned) = c.run(&["migrate", "--dry-run", "class", "gage", "station"]);
        assert!(ok && planned.contains(said), "{planned}");
        assert!(!c.dirty(), "{planned}");
        let (ok, json) = c.run(&[
            "migrate",
            "--format",
            "json",
            "--dry-run",
            "class",
            "gage",
            "station",
        ]);
        assert!(ok, "{json}");
        let json: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            json["removed"][GAGE_CLASS].as_array().map(Vec::len),
            Some(1),
            "{json}"
        );

        let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
        assert!(ok && out.contains(said), "{out}");
        let ont = c.read(".yidam/corpus/station.ont.yml");
        let was = before.replacen("class: gage\n", "class: station\n", 1);
        // The old name is not added in its place.
        assert_eq!(ont, format!("{was}{left}"));
        assert!(c.gate_is_clean(), "{out}");
        let record = c.read(".yidam/migrations/class-rename-class-gage-station.yml");
        assert!(record.contains("removed:"), "{record}");
    }
}

/// #3166: a name another class goes by is refused, and both are named. It was taken, and then
/// `alias-collides` was an error on the other class.
#[test]
fn a_class_rename_onto_another_class_s_alias_is_refused() {
    let c = Corpus::new();
    with_edges(&c, "reach", "aliases: [segment, Gauging-Station]\n");
    assert!(c.gate_is_clean());
    for flag in [&["migrate", "--dry-run"][..], &["migrate"]] {
        let args = [flag, &["class", "gage", "gauging_station"]].concat();
        let (ok, out) = c.run(&args);
        assert!(!ok, "{out}");
        let why = "`gauging_station` is an alias of class `reach`: .yidam/corpus/reach.ont.yml \
                   declares `Gauging-Station` at `aliases[1]`";
        assert!(out.contains(why), "{out}");
        assert!(!c.dirty(), "{out}");
    }
}

/// An alias on a line the rename cannot edit is a refusal, and not a corpus that fails `lint`.
#[test]
fn a_class_rename_refuses_an_alias_it_cannot_drop() {
    let c = Corpus::new();
    with_edges(&c, "gage", "aliases: [station,\n  meter]\n");
    assert!(c.gate_is_clean());
    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(!ok, "{out}");
    assert!(out.contains("gage.ont.yml: `aliases:` is written"), "{out}");
    assert!(!c.dirty(), "{out}");
}

/// The move is not staged (#2847), and git still pairs the two halves of each once it is: `R`, and
/// not a delete and an add, is what lets `--follow` reach a node's earlier history.
#[test]
fn a_class_rename_is_a_rename_to_git_once_it_is_staged() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "class", "gage", "station"]);
    assert!(ok, "{out}");
    c.git(&["add", "-A"]);
    let status = common::git::out(c.path(), &["status", "--porcelain"]);
    let renamed: Vec<&str> = status.lines().filter(|l| l.starts_with("R ")).collect();
    for moved in [
        "gage.ont.yml",
        "gage/canyon-outlet.yml",
        "gage/valley-bridge.yml",
    ] {
        assert!(
            renamed.iter().any(|l| l.contains(moved)),
            "{moved}:\n{status}"
        );
    }
}

// ── edge re-target ────────────────────────────────────────────────────────────

/// What the migration *creates* and cannot do. Which instances should now point elsewhere
/// is a decision about the corpus, and the report's job is to name every one of them.
#[test]
fn an_edge_retarget_predicts_exactly_the_violations_the_gate_then_reports() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "edge", "reach", "measured-by", "concept"]);
    assert!(ok, "{out}");
    assert!(out.contains("2 instance(s) now in violation"), "{out}");

    let (_, lint) = c.run(&["lint", "--warn"]);
    for node in ["reach/lower-canyon.yml", "reach/tailwater.yml"] {
        assert!(out.contains(node), "the migration did not predict {node}");
        assert!(lint.contains(node), "the gate did not report {node}");
    }
    assert!(
        lint.contains("edge-target-class"),
        "the violations must be the ones `edge-target-class` gates on:\n{lint}"
    );
}

#[test]
fn an_edge_retarget_at_a_class_that_does_not_exist_is_refused() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "edge", "reach", "measured-by", "nonesuch"]);
    assert!(!ok, "{out}");
    assert!(out.contains("has no nonesuch.ont.yml"), "{out}");
    assert!(!c.dirty());
}

const GAGE_CLASS: &str = ".yidam/corpus/gage.ont.yml";

/// `gage` with `entries` first among its edges, committed.
fn with_gage_edges(c: &Corpus, entries: &str) {
    let text = c.read(GAGE_CLASS);
    let text = text.replacen("edges:\n", &format!("edges:\n{entries}"), 1);
    std::fs::write(c.path().join(GAGE_CLASS), text).unwrap();
    c.git(&["commit", "-qam", "sketch: more edges on a gage"]);
}

const MEASURED_BY_A_REACH: &str =
    "  - relationship: measured-by\n    target: reach\n    direction: in\n";

/// #3024: it was planned as if `gage` authored it, and left each class naming `concept` as the
/// other end of an edge that the other class did not declare.
#[test]
fn an_edge_retarget_at_the_class_that_does_not_author_it_is_refused() {
    let c = Corpus::new();
    with_gage_edges(&c, MEASURED_BY_A_REACH);
    for args in [
        &[
            "migrate",
            "--dry-run",
            "edge",
            "gage",
            "measured-by",
            "concept",
        ][..],
        &["migrate", "edge", "gage", "measured-by", "concept"],
    ] {
        let (ok, out) = c.run(args);
        assert!(!ok, "{out}");
        let why = "`gage` declares `measured-by` `direction: in`: `reach` authors it";
        assert!(out.contains(why), "{out}");
        assert!(!c.dirty(), "{out}");
    }
}

/// A class can author a relationship and be the other end of one of the same name. Only the edge
/// it authors moves, whichever is declared first, and so does nothing `reach` authors.
#[test]
fn an_edge_retarget_moves_only_the_edge_the_class_authors() {
    let c = Corpus::new();
    let authored = "  - relationship: measured-by\n    target: reach\n    direction: out\n";
    with_gage_edges(&c, &format!("{MEASURED_BY_A_REACH}{authored}"));
    let (gage, reach) = (c.read(GAGE_CLASS), c.read(".yidam/corpus/reach.ont.yml"));
    let (ok, out) = c.run(&["migrate", "edge", "gage", "measured-by", "concept"]);
    assert!(ok, "{out}");
    let moved = authored.replace("reach", "concept");
    assert_eq!(c.read(GAGE_CLASS), gage.replacen(authored, &moved, 1));
    assert_eq!(c.read(".yidam/corpus/reach.ont.yml"), reach);
}

/// `entries` at the end of a class file, which in `streamflow` is the end of its `edges:`.
fn with_last_edges(c: &Corpus, class: &str, entries: &str) {
    let ont = format!(".yidam/corpus/{class}.ont.yml");
    let text = c.read(&ont);
    assert!(
        text.trim_end().ends_with('.'),
        "the fixture drifted:\n{text}"
    );
    std::fs::write(c.path().join(&ont), format!("{text}{entries}")).unwrap();
    c.git(&[
        "commit",
        "-qam",
        "sketch: an edge declared from the other end",
    ]);
}

/// #3051: `reach` authors `measured-by` to `gage`, and `gage` says so from its end. Once `reach`
/// authors it to `concept`, nothing authors it to `gage`, so that mirror goes. It was rewritten
/// to say that `concept` authors the edge to `gage`, which no class declares. The plan says what
/// became of it, and that `concept` has none.
#[test]
fn an_edge_retarget_removes_the_mirror_at_the_old_target() {
    let c = Corpus::new();
    let (gage, concept) = (c.read(GAGE_CLASS), c.read(".yidam/corpus/concept.ont.yml"));
    with_last_edges(
        &c,
        "gage",
        &format!("  # from the other end\n{MEASURED_BY_A_REACH}"),
    );
    assert!(c.gate_is_clean());

    let (ok, plan) = c.run(&[
        "migrate",
        "--dry-run",
        "edge",
        "reach",
        "measured-by",
        "concept",
    ]);
    assert!(ok, "{plan}");
    for said in [
        ".yidam/corpus/reach.ont.yml:19  gage → concept",
        ".yidam/corpus/gage.ont.yml:24  - relationship: measured-by removed",
        "    # from the other end\n    - relationship: measured-by\n      target: reach\n      direction: in\n",
        "The declaration at the other end:",
        "`gage` declared `measured-by` `direction: in` from `reach`. `reach` no longer authors \
         it to `gage`, so that declaration is removed.",
        "`concept` declares no `measured-by` `direction: in` from `reach`. One is optional and \
         this writes none: add it to .yidam/corpus/concept.ont.yml",
        "2 instance(s) now in violation",
    ] {
        assert!(plan.contains(said), "{said}\n{plan}");
    }
    assert!(!plan.contains("reach → concept"), "{plan}");
    assert!(!c.dirty(), "{plan}");

    let (ok, out) = c.run(&["migrate", "edge", "reach", "measured-by", "concept"]);
    assert!(ok, "{out}");
    assert_eq!(c.read(GAGE_CLASS), gage, "the mirror, and only it, is gone");
    assert_eq!(c.read(".yidam/corpus/concept.ont.yml"), concept);
    assert!(c
        .read(".yidam/corpus/reach.ont.yml")
        .contains("  - relationship: measured-by\n    target: concept\n    direction: out\n"));
    // What the mirror said is in the record, since it is written nowhere else.
    let record =
        c.read(".yidam/migrations/edge-retarget-reach-measured-by-now-targets-concept.yml");
    assert!(record.contains("direction: in"), "{record}");
    // The instances the plan named are the gate's findings, and it has no other.
    c.gate_reports_only(&["reach/lower-canyon.yml", "reach/tailwater.yml"]);
}

/// A plan that names no instance leaves a corpus the gate passes (#3051). With the mirror
/// rewritten, `concept` read as a class that authors the edge, and `lint` reported its nodes.
/// Where the new target already declares the mirror, the plan does not say that it has none.
#[test]
fn an_edge_retarget_no_instance_uses_leaves_the_gate_clean() {
    let c = Corpus::new();
    let reach = c.read(".yidam/corpus/reach.ont.yml");
    let mirror = "  - relationship: upstream-of\n    target: gage\n    direction: in\n";
    with_gage_edges(
        &c,
        "  - relationship: upstream-of\n    target: reach\n    direction: out\n    description: d.\n",
    );
    with_last_edges(&c, "concept", mirror);
    let concept = c.read(".yidam/corpus/concept.ont.yml");
    with_last_edges(&c, "reach", mirror);
    // `reach` is now a class an edge is meant to land on, and one of its nodes has no link to it.
    c.gate_reports_only(&["reach/lower-canyon.yml: nothing links to this node"]);

    let (ok, out) = c.run(&["migrate", "edge", "gage", "upstream-of", "concept"]);
    assert!(ok, "{out}");
    assert!(!out.contains("in violation"), "{out}");
    assert!(out.contains("so that declaration is removed"), "{out}");
    assert!(!out.contains("declares no `upstream-of`"), "{out}");
    assert_eq!(c.read(".yidam/corpus/reach.ont.yml"), reach);
    assert_eq!(c.read(".yidam/corpus/concept.ont.yml"), concept);
    assert!(c.gate_is_clean(), "{out}");
}

/// A class may author an edge at itself and say so from the other end in the same file. Both
/// are in one file, and the mirror goes from it as it would from another (#3051).
#[test]
fn an_edge_retarget_removes_a_mirror_the_class_holds_itself() {
    let c = Corpus::new();
    let reach = c.read(".yidam/corpus/reach.ont.yml");
    assert!(reach.contains("  - relationship: downstream-of\n    target: reach\n"));
    with_last_edges(
        &c,
        "reach",
        "  - relationship: downstream-of\n    target: reach\n    direction: in\n",
    );
    assert!(c.gate_is_clean());
    let (ok, out) = c.run(&["migrate", "edge", "reach", "downstream-of", "concept"]);
    assert!(ok, "{out}");
    let moved = reach.replacen(
        "  - relationship: downstream-of\n    target: reach\n",
        "  - relationship: downstream-of\n    target: concept\n",
        1,
    );
    assert_eq!(c.read(".yidam/corpus/reach.ont.yml"), moved, "{out}");
    assert!(out.contains("1 instance(s) now in violation"), "{out}");
    c.gate_reports_only(&["reach/lower-canyon.yml"]);
}

/// The mirror stays where the class still authors the relationship to the old target by another
/// declaration: what it says is still true.
#[test]
fn an_edge_retarget_keeps_a_mirror_that_is_still_true() {
    let c = Corpus::new();
    let near =
        "  - relationship: near\n    target: reach\n    direction: out\n    description: d.\n";
    with_gage_edges(&c, &format!("{near}{near}"));
    with_last_edges(
        &c,
        "reach",
        "  - relationship: near\n    target: gage\n    direction: in\n",
    );
    let reach = c.read(".yidam/corpus/reach.ont.yml");
    let (ok, out) = c.run(&["migrate", "edge", "gage", "near", "concept"]);
    assert!(ok, "{out}");
    assert_eq!(c.read(".yidam/corpus/reach.ont.yml"), reach, "{out}");
    assert!(!out.contains("The declaration at the other end"), "{out}");
    let gage = c.read(GAGE_CLASS);
    assert!(
        gage.contains(&format!("{}{near}", near.replace("reach", "concept"))),
        "{gage}"
    );
}

// ── refusals and the record ───────────────────────────────────────────────────

#[test]
fn migrations_that_cannot_proceed_write_nothing() {
    let c = Corpus::new();
    let cases: [&[&str]; 6] = [
        &["migrate", "class", "nonesuch", "other"],
        &["migrate", "class", "gage", "reach"],
        &["migrate", "property", "gage", "nonesuch", "x"],
        &["migrate", "property", "gage", "parameter", "units"],
        &["migrate", "retype", "gage", "parameter", "string"],
        &["migrate", "edge", "gage", "nonesuch", "concept"],
    ];
    for args in cases {
        let (ok, out) = c.run(args);
        assert!(!ok, "{args:?} should be refused:\n{out}");
        assert!(out.contains("Cannot migrate"), "{args:?}:\n{out}");
        assert!(!c.dirty(), "{args:?} touched the tree");
    }
}

/// A new name goes into the file bare, so one YAML reads as something else is refused before
/// anything is written (#2928). `true` and `null` would parse, and stop being the name, and
/// `yes` would to a YAML 1.1 reader, as the Python SDK is.
#[test]
fn a_new_name_no_query_can_write_is_refused_and_writes_nothing() {
    let c = Corpus::new();
    // Nothing links to it, so no `target:` stands in the way of renaming it.
    let lone = c.path().join(".yidam/corpus/lone.ont.yml");
    std::fs::write(lone, "class: lone\nlabel: Lone\n").unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "establish: a class nothing links to"]);
    for name in [
        "a: b", "a\\q: b", "a b", "a #b", "a/b", "", "9a", "true", "null", "yes", "Off",
    ] {
        for (kind, args) in [
            ("property", ["migrate", "property", "gage", "units", name]),
            ("type", ["migrate", "retype", "gage", "units", name]),
        ] {
            let (ok, out) = c.run(&args);
            assert!(!ok, "{args:?} should be refused:\n{out}");
            let why = format!("`{name}` is not a {kind} name");
            assert!(out.contains(&why), "{args:?}:\n{out}");
            assert!(!c.dirty(), "{args:?} touched the tree");
        }
        let (ok, out) = c.run(&["migrate", "class", "lone", name]);
        assert!(!ok, "{name:?} should be refused:\n{out}");
        assert!(
            out.contains(&format!("`{name}` is not a class name")),
            "{out}"
        );
        assert!(!c.dirty(), "{name:?} touched the tree");
    }
}

/// The rule turns away no name a corpus in this repository gives a class, a property or a type.
#[test]
fn every_name_an_example_uses_can_be_migrated_to() {
    let root = repo_root();
    let mut names = std::collections::BTreeSet::new();
    for file in tracked_under(&root, "examples/") {
        let Some(class) = file.strip_suffix(".ont.yml") else {
            continue;
        };
        names.insert(class.rsplit('/').next().unwrap().to_string());
        let text = std::fs::read_to_string(root.join(&file)).unwrap();
        let ont: yidam_core::yaml::Value = yidam_core::yaml::from_str(&text).unwrap();
        for p in ont["properties"].as_sequence().into_iter().flatten() {
            names.extend(
                ["name", "type"]
                    .iter()
                    .filter_map(|k| Some(p[*k].as_str()?.to_string())),
            );
        }
    }
    assert!(names.len() > 50, "the examples were not read: {names:?}");
    let c = Corpus::new();
    for name in &names {
        let (_, out) = c.run(&["migrate", "property", "gage", "units", name, "--dry-run"]);
        assert!(!out.contains("is not a property name"), "{out}");
    }
}

#[test]
fn a_dry_run_prints_the_plan_and_changes_nothing() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "--dry-run", "class", "gage", "station"]);
    assert!(ok, "{out}");
    assert!(out.contains("Would migrate"), "{out}");
    assert!(!c.dirty(), "a dry run wrote to the tree");
    assert!(
        !c.path().join(".yidam/migrations").exists(),
        "and wrote a record"
    );
}

#[test]
fn a_dry_run_prints_json_when_json_is_asked_for() {
    let c = Corpus::new();
    let (ok, out) = c.run(&[
        "migrate",
        "--dry-run",
        "--format",
        "json",
        "class",
        "gage",
        "station",
    ]);
    assert!(ok, "{out}");
    let report: serde_json::Value = serde_json::from_str(&out)
        .unwrap_or_else(|e| panic!("`--format json` did not print JSON ({e}): {out:.400}"));
    assert!(report.is_object(), "{out:.400}");
    assert!(!c.dirty(), "a dry run wrote to the tree");
}

/// The mechanical half of the event, kept because a migration is otherwise a wave of edits
/// under one subject with nothing saying which operation produced them.
#[test]
fn an_applied_migration_writes_a_record_naming_what_it_touched() {
    let c = Corpus::new();
    let (ok, _) = c.run(&["migrate", "edge", "reach", "measured-by", "concept"]);
    assert!(ok);

    let dir = c.path().join(".yidam/migrations");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(&file).unwrap();

    assert!(text.contains("operation: edge-retarget"), "{text}");
    assert!(text.contains(".yidam/corpus/reach.ont.yml"), "{text}");
    // The violations belong in the record: the next reader of this file is the person who
    // has to deal with them.
    assert!(text.contains("lower-canyon.yml"), "{text}");
    // And it says where the ARGUMENT lives, which is not here.
    assert!(text.contains(".yidam/decisions/"), "{text}");
}

/// The commit subject must be in the closed vocabulary — `lint --commits` reports anything
/// else, and `classify_commit` files an unrecognized verb as Epistemic.
#[test]
fn the_suggested_commit_subject_uses_a_recognized_verb() {
    let c = Corpus::new();
    let (ok, out) = c.run(&[
        "migrate",
        "--dry-run",
        "property",
        "gage",
        "parameter",
        "code",
    ]);
    assert!(ok, "{out}");
    let subject = out
        .lines()
        .find_map(|l| l.strip_prefix("commit: "))
        .expect("a commit subject");
    let verb = subject.split(':').next().unwrap();
    assert!(
        yidam_core::git::is_recognized_verb(verb),
        "`{verb}` is not in the closed vocabulary"
    );
}

// ── the findings lift ─────────────────────────────────────────────────────────

/// The node the lift is run against, carrying a paragraph as a released binary wrote one.
///
/// Written literally rather than drafted: #712 deleted the machinery that composed these, so no
/// version of this tree can produce one to migrate.
pub(crate) const NODE: &str = ".yidam/corpus/gage/canyon-outlet.yml";

pub(crate) fn carrying_a_legacy_paragraph(c: &Corpus) -> String {
    let before = c.read(NODE);
    let text = before.replace(
        "properties:",
        "\n  Opened by `yidam propose` at 8d35441 [orphan-in] — nothing links to this node. \
         What follows\n  from that is unresolved here: `yidam propose` carries findings into \
         the corpus and does\n  not answer them. [open]\nproperties:",
    );
    assert_ne!(text, before, "the fixture node has no `properties:` key");
    std::fs::write(c.path().join(NODE), &text).unwrap();
    c.git(&["add", "-A"]);
    c.git(&[
        "commit",
        "-q",
        "-m",
        "establish: a question an earlier release opened",
    ]);
    before
}

#[test]
fn a_dry_run_of_a_findings_lift_prints_the_plan_and_changes_nothing() {
    let c = Corpus::new();
    let with_paragraph = {
        carrying_a_legacy_paragraph(&c);
        c.read(NODE)
    };
    let (ok, out) = c.run(&["migrate", "--dry-run", "findings"]);
    assert!(ok, "{out}");
    assert!(out.contains("Would migrate"), "{out}");
    assert!(out.contains("orphan-in"), "{out}");
    assert_eq!(c.read(NODE), with_paragraph, "a dry run rewrote the node");
    assert!(!c.dirty(), "a dry run wrote to the tree");
    assert!(
        !c.path().join(".yidam/migrations").exists(),
        "a dry run wrote a record"
    );
}

/// The lift itself: the paragraph becomes a record, the corpus still gates, and a record of the
/// migration names the node it touched.
#[test]
fn a_findings_lift_replaces_the_paragraph_and_the_corpus_still_gates() {
    let c = Corpus::new();
    let before = carrying_a_legacy_paragraph(&c);

    let (ok, out) = c.run(&["migrate", "findings"]);
    assert!(ok, "{out}");
    assert!(out.contains("Migrated"), "{out}");

    let after = c.read(NODE);
    assert!(
        !after.contains("Opened by `yidam propose` at"),
        "the paragraph survived:\n{after}"
    );
    assert!(after.contains("check: orphan-in"), "{after}");
    assert!(after.contains("opened_at: 8d35441"), "{after}");
    // Everything the node said before the paragraph arrived is still there, byte for byte, up
    // to the record appended at the end.
    for line in before.lines().filter(|l| !l.trim().is_empty()) {
        assert!(after.contains(line), "the lift dropped `{line}`:\n{after}");
    }
    assert!(c.gate_is_clean(), "the lift left the corpus failing");

    let dir = c.path().join(".yidam/migrations");
    let record = std::fs::read_dir(&dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(&record).unwrap();
    assert!(text.contains("operation: findings"), "{text}");
    assert!(text.contains(NODE), "{text}");
}

/// Run twice, and the second run has nothing to do — the property that makes this safe to run
/// over a corpus part-way through the lift.
#[test]
fn a_findings_lift_is_idempotent() {
    let c = Corpus::new();
    carrying_a_legacy_paragraph(&c);
    assert!(c.run(&["migrate", "findings"]).0);
    let once = c.read(NODE);

    let (ok, out) = c.run(&["migrate", "findings"]);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to lift"), "{out}");
    assert_eq!(c.read(NODE), once, "a second run rewrote the node");
}

/// A corpus that never ran the old `propose` gets told so, rather than being told it migrated
/// nothing.
#[test]
fn a_corpus_with_no_paragraphs_says_there_is_nothing_to_lift() {
    let c = Corpus::new();
    let (ok, out) = c.run(&["migrate", "findings"]);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to lift"), "{out}");
    assert!(!c.dirty(), "it wrote to a corpus with nothing to migrate");
}

// ── routes ───────────────────────────────────────────────────────────────────

/// `AGENTS.md` as a derivation made before RFC-0039 carries it: the whole-file list, a wrapped
/// bullet, prose on both sides, and an owner's section after.
pub(crate) const OLD_AGENTS: &str = "\
# AGENTS.md

## Before taking substantive action

Read the vendored prelude. It is the model this repository runs on, and it is not
negotiable from inside the repo:

- [Identity](.yidam/.vendor/prelude/IDENTITY.md) — what this kind of repository is
- [Agent conduct](.yidam/.vendor/prelude/guidelines/agent-conduct.md) — behavioral norms,
  including the `[verified]` / `[inference]` / `[open]` claim tags
- [Phases](.yidam/.vendor/prelude/PHASES.md) — how a unit of inquiry is bounded and committed

Files under `.yidam/.vendor/` are read-only.

## Domain gates

An owner's section, edited by hand.
";

/// The example corpus with an old `AGENTS.md` and, unless `vendored` is false, the routes the
/// template ships vendored beside it.
pub(crate) fn with_old_agents(c: &Corpus, agents: &str, vendored: bool) {
    std::fs::write(c.path().join("AGENTS.md"), agents).unwrap();
    if vendored {
        let to = c.path().join(".yidam/.vendor/prelude/routes.yml");
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(repo_root().join("yidam/prelude/routes.yml"), &to).unwrap();
    }
    c.git(&["add", "-A"]);
    c.git(&[
        "commit",
        "-q",
        "-m",
        "vendor: a prelude that carries routes",
    ]);
}

#[test]
fn a_dry_run_of_migrate_routes_names_the_list_and_changes_nothing() {
    let c = Corpus::new();
    with_old_agents(&c, OLD_AGENTS, true);
    let (ok, out) = c.run(&["migrate", "--dry-run", "routes"]);
    assert!(ok, "{out}");
    assert!(out.contains("Would migrate"), "{out}");
    assert!(out.contains("AGENTS.md:8-11"), "{out}");
    // The commit-subject special case: its unit is a bullet, and a generic edit count would
    // report that it did nothing.
    assert!(
        out.contains("(3 bullet(s) across 1 file(s))"),
        "the commit subject does not count the bullets: {out}"
    );
    assert!(!c.dirty(), "a dry run wrote to the tree");
}

/// The migration itself: the list becomes a block the generator already agrees with, and no
/// other line of the file moves.
#[test]
fn migrate_routes_replaces_the_list_and_nothing_else() {
    let c = Corpus::new();
    with_old_agents(&c, OLD_AGENTS, true);

    let (ok, out) = c.run(&["migrate", "routes"]);
    assert!(ok, "{out}");
    assert!(out.contains("Migrated"), "{out}");
    assert!(out.contains("record: .yidam/migrations/routes-"), "{out}");

    let after = c.read("AGENTS.md");
    assert!(after.contains("<!-- REGEN: yidam routes\n"), "{after}");
    assert!(after.contains("### On every occasion"), "{after}");
    assert!(
        !after.contains("claim tags\n- [Phases]"),
        "the old list survived:\n{after}"
    );
    for kept in [
        "## Before taking substantive action\n\nRead the vendored prelude.",
        "negotiable from inside the repo:\n\n<!-- REGEN: yidam routes\n",
        "<!-- /REGEN -->\n\nFiles under `.yidam/.vendor/` are read-only.",
        "## Domain gates\n\nAn owner's section, edited by hand.\n",
    ] {
        assert!(after.contains(kept), "`{kept}` did not survive:\n{after}");
    }

    // Rendered, not a placeholder: the generator finds the block and has nothing to change.
    let (ok, out) = c.run(&["regen", "routes"]);
    assert!(ok, "{out}");
    assert_eq!(
        c.read("AGENTS.md"),
        after,
        "`yidam regen routes` rewrote the block"
    );

    // And it reaches it: a hand-edited route line is put back.
    let edited = after.replacen("### On every occasion", "### On most occasions", 1);
    std::fs::write(c.path().join("AGENTS.md"), &edited).unwrap();
    assert!(c.run(&["regen", "routes"]).0);
    assert_eq!(
        c.read("AGENTS.md"),
        after,
        "`yidam regen routes` did not reach the block"
    );
}

#[test]
fn migrate_routes_is_idempotent() {
    let c = Corpus::new();
    with_old_agents(&c, OLD_AGENTS, true);
    assert!(c.run(&["migrate", "routes"]).0);
    let once = c.read("AGENTS.md");

    let (ok, out) = c.run(&["migrate", "routes"]);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert_eq!(c.read("AGENTS.md"), once, "a second run rewrote the file");
}

/// An owner's line in the list refuses the whole migration, and the refusal hands over the
/// block to paste. This is the `render_migrate` dispatch: the generic refusal prints no block.
#[test]
fn an_owners_line_in_the_list_refuses_and_prints_the_block() {
    let c = Corpus::new();
    let agents = OLD_AGENTS.replace(
        "- [Phases]",
        "- [Our field guide](docs/field-guide.md) — read before any gauge work\n- [Phases]",
    );
    with_old_agents(&c, &agents, true);

    let (ok, out) = c.run(&["migrate", "routes"]);
    assert!(!ok, "{out}");
    assert!(out.contains("Cannot migrate"), "{out}");
    assert!(
        out.contains("Our field guide"),
        "the refusal does not name the line: {out}"
    );
    assert!(
        out.contains("<!-- REGEN: yidam routes\n") && out.contains("### On every occasion"),
        "the refusal does not print the block to paste: {out}"
    );
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

#[test]
fn a_missing_heading_refuses_and_prints_the_block() {
    let c = Corpus::new();
    with_old_agents(
        &c,
        "# AGENTS.md\n\nThirty-seven lines, no route list.\n",
        true,
    );
    let (ok, out) = c.run(&["migrate", "routes"]);
    assert!(!ok, "{out}");
    assert!(out.contains("Before taking substantive action"), "{out}");
    assert!(out.contains("<!-- /REGEN -->"), "{out}");
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

/// Before a re-vendor there is nothing to render, and the working list is not traded for a
/// placeholder.
#[test]
fn migrate_routes_before_a_revendor_refuses() {
    let c = Corpus::new();
    with_old_agents(&c, OLD_AGENTS, false);
    let (ok, out) = c.run(&["migrate", "routes"]);
    assert!(!ok, "{out}");
    assert!(out.contains("yidam-vendor-update"), "{out}");
    assert_eq!(c.read("AGENTS.md"), OLD_AGENTS);
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

// ── scaffold ─────────────────────────────────────────────────────────────────

/// The scaffold's own `ci.yml` and the template `CLAUDE.md` as a derivation made before #1054
/// carries them: the markers stripped, and an owner's job and section added outside where they
/// would go. The `CLAUDE.md` is a fixture, because the scaffold's own now holds only an import.
pub(crate) fn with_old_scaffold(c: &Corpus) -> (String, String) {
    let unmark = |text: String| -> String {
        text.lines()
            .filter(|l| !l.contains("<!-- YIDAM:") && !l.contains("<!-- /YIDAM:"))
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    };
    let ci = unmark(
        std::fs::read_to_string(repo_root().join("sadhana/github/workflows/ci.yml")).unwrap(),
    ) + "\n  ours:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make ours\n";
    let claude = std::fs::read_to_string(
        repo_root().join("yidam/cli/tests/fixtures/scaffold/claude-before-regions.md"),
    )
    .unwrap()
        + "\n## Ours\n\nDomain notes.\n";
    std::fs::create_dir_all(c.path().join(".github/workflows")).unwrap();
    std::fs::create_dir_all(c.path().join(".claude")).unwrap();
    std::fs::write(c.path().join(".github/workflows/ci.yml"), &ci).unwrap();
    std::fs::write(c.path().join(".claude/CLAUDE.md"), &claude).unwrap();
    c.git(&["add", "-A"]);
    c.git(&[
        "commit",
        "-q",
        "-m",
        "vendor: the scaffold before its regions",
    ]);
    (ci, claude)
}

#[test]
fn a_dry_run_of_migrate_scaffold_names_the_regions_and_changes_nothing() {
    let c = Corpus::new();
    with_old_scaffold(&c);
    let (ok, out) = c.run(&["migrate", "--dry-run", "scaffold"]);
    assert!(ok, "{out}");
    assert!(out.contains("Would migrate"), "{out}");
    assert!(
        out.contains(".github/workflows/ci.yml  the region takes in: privacy, corpus"),
        "{out}"
    );
    assert!(out.contains("## The short version"), "{out}");
    assert!(
        out.contains(".claude/settings.json  adds the loop's hooks: SessionStart, Stop"),
        "{out}"
    );
    assert!(out.contains("(3 file(s) across 3 file(s))"), "{out}");
    assert!(!c.dirty(), "a dry run wrote to the tree");
}

/// The migration puts back the scaffold's regions exactly: every line it wraps is the
/// template's, and every line outside is where the owner left it.
#[test]
fn migrate_scaffold_marks_the_template_s_part_and_nothing_else() {
    let c = Corpus::new();
    let (ci_before, claude_before) = with_old_scaffold(&c);
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(ok, "{out}");
    assert!(out.contains("record: .yidam/migrations/scaffold-"), "{out}");

    let ci = c.read(".github/workflows/ci.yml");
    let claude = c.read(".claude/CLAUDE.md");
    // Stripping the markers again gives back what was there: nothing added, nothing lost.
    let unmark = |t: &str| {
        t.lines()
            .filter(|l| !l.trim().is_empty())
            .filter(|l| !l.contains("<!-- YIDAM:") && !l.contains("<!-- /YIDAM:"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(unmark(&claude), unmark(&claude_before), "{claude}");
    let mut had: Vec<&str> = ci_before.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut has: Vec<&str> = ci
        .lines()
        .filter(|l| {
            !l.trim().is_empty() && !l.contains("<!-- YIDAM:CI") && !l.contains("<!-- /YIDAM:CI")
        })
        .collect();
    had.sort_unstable();
    has.sort_unstable();
    assert_eq!(has, had, "the workflow gained or lost a line");

    // And the region holds the gate jobs and not the owner's.
    let region = ci
        .split("<!-- YIDAM:CI -->")
        .nth(1)
        .unwrap()
        .split("<!-- /YIDAM:CI -->")
        .next()
        .unwrap();
    assert!(
        region.contains("\n  privacy:\n") && region.contains("\n  corpus:\n"),
        "{ci}"
    );
    assert!(
        !region.contains("\n  ours:\n") && !region.contains("\n  detect:\n"),
        "{ci}"
    );
    let region = claude
        .split("<!-- YIDAM:CLAUDE -->")
        .nth(1)
        .unwrap()
        .split("<!-- /YIDAM:CLAUDE -->")
        .next()
        .unwrap();
    assert!(
        region.contains("## The short version") && !region.contains("## Ours"),
        "{claude}"
    );

    // The hooks, created where there was no settings file: the scaffold's, exactly (#1444).
    assert_eq!(
        c.read(".claude/settings.json"),
        std::fs::read_to_string(repo_root().join("sadhana/root/claude-settings.json")).unwrap()
    );

    // Idempotent.
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert!(
        out.contains(".claude/settings.json  already runs the loop's hooks"),
        "{out}"
    );
}

/// A settings file of the owner's own gets the hooks and keeps every byte it had; one that
/// declares its own `hooks` refuses the whole migration and writes nothing.
#[test]
fn migrate_scaffold_adds_hooks_to_an_owner_s_settings_or_refuses() {
    let c = Corpus::new();
    with_old_scaffold(&c);
    let owner = "{\n  \"permissions\": { \"allow\": [\"Bash(ls)\"] }\n}\n";
    std::fs::write(c.path().join(".claude/settings.json"), owner).unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "edit: our settings"]);
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(ok, "{out}");
    let settings = c.read(".claude/settings.json");
    assert!(settings.ends_with(&owner[1..]), "{settings}");
    assert!(settings.contains("yidam hook session-start"), "{settings}");

    let c = Corpus::new();
    with_old_scaffold(&c);
    std::fs::write(
        c.path().join(".claude/settings.json"),
        "{\"hooks\": {\"Stop\": []}}\n",
    )
    .unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "edit: our hooks"]);
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(!ok, "{out}");
    assert!(out.contains("declares its own `hooks`"), "{out}");
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

/// `.agents/hooks.json` is written only when asked for, once, and an owner's own is left as it
/// was with the member to add (#2554).
#[test]
fn migrate_scaffold_wires_antigravity_only_when_asked() {
    const HOOKS: &str = ".agents/hooks.json";
    const ASK: [&str; 4] = ["migrate", "scaffold", "--entry", "antigravity-hooks"];

    let c = Corpus::new();
    with_old_scaffold(&c);
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(ok, "{out}");
    assert!(!c.path().join(".agents").exists(), "{out}");

    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: scaffold"]);
    let (ok, out) = c.run(&ASK);
    assert!(ok, "{out}");
    let written = c.read(HOOKS);
    assert!(
        written.contains("yidam hook session-start --harness antigravity"),
        "{written}"
    );

    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: antigravity"]);
    let (ok, out) = c.run(&ASK);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert!(
        out.contains(".agents/hooks.json  already in place"),
        "{out}"
    );
    assert!(!c.dirty(), "a second run wrote to the tree");

    let owner = "{ \"mine\": { \"Stop\": [] } }\n";
    std::fs::write(c.path().join(HOOKS), owner).unwrap();
    c.git(&["commit", "-q", "-am", "edit: our hooks"]);
    let (ok, out) = c.run(&ASK);
    assert!(!ok, "{out}");
    assert!(out.contains("\"yidam\": {"), "{out}");
    assert!(
        out.contains("yidam hook session-start --harness antigravity"),
        "{out}"
    );
    assert_eq!(c.read(HOOKS), owner);
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

/// `--entry codex-hooks` writes both hooks, says they need trusting, and leaves an owner's file
/// alone (#2561).
#[test]
fn migrate_scaffold_wires_codex_only_when_asked() {
    const HOOKS: &str = ".codex/hooks.json";
    const ASK: [&str; 4] = ["migrate", "scaffold", "--entry", "codex-hooks"];

    let c = Corpus::new();
    with_old_scaffold(&c);
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(ok, "{out}");
    assert!(!c.path().join(".codex").exists(), "{out}");

    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: scaffold"]);
    let (ok, out) = c.run(&ASK);
    assert!(ok, "{out}");
    assert!(out.contains("`/hooks`"), "{out}");
    let written = c.read(HOOKS);
    for command in ["yidam hook session-start", "yidam hook stop"] {
        assert!(written.contains(command), "{written}");
    }

    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: codex"]);
    let (ok, out) = c.run(&ASK);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert!(out.contains(".codex/hooks.json  already in place"), "{out}");
    assert!(!c.dirty(), "a second run wrote to the tree");

    let owner = "{ \"hooks\": { \"Stop\": [] } }\n";
    std::fs::write(c.path().join(HOOKS), owner).unwrap();
    c.git(&["commit", "-q", "-am", "edit: our hooks"]);
    let (ok, out) = c.run(&ASK);
    assert!(!ok, "{out}");
    assert!(out.contains("yidam hook session-start"), "{out}");
    assert_eq!(c.read(HOOKS), owner);
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

/// `--entry codex-mcp` writes the server's table, previews it, and leaves an owner's file alone
/// (#2560).
#[test]
fn migrate_scaffold_wires_codex_mcp_only_when_asked() {
    const CONFIG: &str = ".codex/config.toml";
    const ASK: [&str; 4] = ["migrate", "scaffold", "--entry", "codex-mcp"];

    let c = Corpus::new();
    with_old_scaffold(&c);
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(ok, "{out}");
    assert!(!c.path().join(".codex").exists(), "{out}");
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: scaffold"]);

    let (ok, out) = c.run(&["migrate", "--dry-run", "scaffold", "--entry", "codex-mcp"]);
    assert!(ok, "{out}");
    assert!(out.contains(CONFIG), "{out}");
    assert!(!c.path().join(".codex").exists(), "a dry run wrote: {out}");

    let (ok, out) = c.run(&ASK);
    assert!(ok, "{out}");
    assert!(out.contains("trust the project"), "{out}");
    let written = c.read(CONFIG);
    assert!(written.starts_with("[mcp_servers.yidam]\n"), "{written}");
    // Relocatable: it names no directory of this checkout's.
    assert!(
        !written.contains(&c.path().display().to_string()),
        "{written}"
    );

    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: codex"]);
    let (ok, out) = c.run(&ASK);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert!(
        out.contains(".codex/config.toml  already in place"),
        "{out}"
    );
    assert!(!c.dirty(), "a second run wrote to the tree");

    // The snippet the docs gave before: refused, saying what to put there.
    let owner = "model = \"o\"\n\n[mcp_servers.yidam]\ncommand = \"yidam\"\n";
    std::fs::write(c.path().join(CONFIG), owner).unwrap();
    c.git(&["commit", "-q", "-am", "edit: our server"]);
    let (ok, out) = c.run(&ASK);
    assert!(!ok, "{out}");
    assert!(out.contains("skips the pin"), "{out}");
    assert!(out.contains("command = \"sh\""), "{out}");
    assert_eq!(c.read(CONFIG), owner);
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

/// The server `.codex/config.toml` declares serves the corpus Codex was started in, from that
/// corpus's own pin (#2560). Two corpora with different pins, a linked worktree, a path with a
/// space, a nested start directory and a move.
#[cfg(unix)]
#[test]
fn the_codex_server_answers_for_its_own_corpus_from_its_own_pin() {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::process::Stdio;

    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap().join("my repos");
    let exe = |path: &Path, says: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("#!/bin/sh\necho \"{says} $*\"\n")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let corpus = |name: &str| -> PathBuf {
        let root = base.join(name);
        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        std::fs::create_dir_all(root.join("notes/deep")).unwrap();
        std::fs::write(root.join(".yidam/.keep"), "").unwrap();
        common::git::init(&root, "fixture@yidam.test", "Fixture");
        let (ok, out) = {
            let r = common::run(&root, &["migrate", "scaffold", "--entry", "codex-mcp"]);
            (r.code == 0, r.stderr)
        };
        assert!(ok, "{out}");
        common::git::git(&root, &["add", "-A"]);
        common::git::git(&root, &["commit", "-q", "-m", "genesis: fixture"]);
        root
    };
    // Codex's own PATH: a `yidam` that is nobody's pin.
    let global = base.join("global");
    exe(&global.join("yidam"), "global");
    let path = format!("{}:{}", global.display(), std::env::var("PATH").unwrap());

    let serve = |root: &Path, env: &[(&str, &Path)]| {
        let config: toml::Table =
            toml::from_str(&std::fs::read_to_string(root.join(".codex/config.toml")).unwrap())
                .unwrap();
        let server = &config["mcp_servers"]["yidam"];
        let mut cmd = common::cleared(server["command"].as_str().unwrap());
        // Untracked while empty, so a worktree has none.
        std::fs::create_dir_all(root.join("notes/deep")).unwrap();
        cmd.current_dir(root.join("notes/deep"))
            .args(
                server["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| a.as_str().unwrap()),
            )
            .env("PATH", &path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        // A stub exits without reading, so a broken pipe here is not a failure.
        let _ =
            child.stdin.take().unwrap().write_all(
                b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n",
            );
        let out = child.wait_with_output().unwrap();
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let serves = |err: &str, root: &Path, pin: &Path| {
        assert!(
            err.contains(&format!("corpus {}\n", root.display())),
            "{err}"
        );
        let binary = err.lines().find(|l| l.starts_with("binary: yidam "));
        let pin = pin.join(".yidam/bin/yidam").display().to_string();
        assert!(binary.is_some_and(|l| l.ends_with(&pin)), "{err}");
    };

    let one = corpus("one");
    let two = corpus("two");
    common::install_pin(&one);
    exe(&two.join(".yidam/bin/yidam"), "two's pin");

    let (out, err) = serve(&one, &[]);
    serves(&err, &one, &one);
    let head = common::git::out(&one, &["rev-parse", "--short", "HEAD"]);
    assert!(
        out.contains(&format!("\"commit\":\"{}\"", head.trim())),
        "{out}"
    );
    let (out, _) = serve(&two, &[]);
    assert_eq!(out, "two's pin serve --mcp\n");

    // A linked worktree has no pin until it is built, and then has its own.
    let linked = base.join("one linked");
    common::git::git(
        &one,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    let (out, _) = serve(&linked, &[]);
    assert_eq!(out, "global serve --mcp\n");
    common::install_pin(&linked);
    let (_, err) = serve(&linked, &[]);
    serves(&err, &linked, &linked);

    // Moved: nothing in the file names where it was.
    let moved = base.join("one moved");
    std::fs::rename(&one, &moved).unwrap();
    let (_, err) = serve(&moved, &[]);
    serves(&err, &moved, &moved);

    // A shared corpus is still the reader's to name, and a binary too.
    let (_, err) = serve(&moved, &[("YIDAM_ROOT", &two)]);
    serves(&err, &two, &moved);
    let (out, _) = serve(&moved, &[("YIDAM_BIN", &global.join("yidam"))]);
    assert_eq!(out, "global serve --mcp\n");
}

/// A `.vscode/mcp.json` with a comment and a trailing comma already has its server, and one that
/// cannot be read is said to be unreadable (#2574).
#[test]
fn migrate_scaffold_reads_vscode_s_mcp_file_as_vscode_does() {
    const CONFIG: &str = ".vscode/mcp.json";
    const ASK: [&str; 4] = ["migrate", "scaffold", "--entry", "vscode-mcp"];
    const OWNER: &str = "{\n  // our servers\n  \"servers\": {\n    \"yidam\": { \"command\": \
                         \"yidam\", \"args\": [\"serve\", \"--mcp\"] },\n  }\n}\n";

    let c = Corpus::new();
    with_old_scaffold(&c);
    std::fs::create_dir_all(c.path().join(".vscode")).unwrap();
    std::fs::write(c.path().join(CONFIG), OWNER).unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "edit: our servers"]);
    let (ok, out) = c.run(&ASK);
    assert!(ok, "{out}");
    assert!(out.contains(".vscode/mcp.json  already in place"), "{out}");
    assert_eq!(c.read(CONFIG), OWNER);

    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: scaffold"]);
    std::fs::write(c.path().join(CONFIG), "{ \"servers\": {").unwrap();
    c.git(&["commit", "-q", "-am", "edit: half a file"]);
    let (ok, out) = c.run(&ASK);
    assert!(!ok, "{out}");
    assert!(out.contains("is not JSON this can read"), "{out}");
    assert!(!out.contains("without a `yidam` server"), "{out}");
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

/// An owner's section between two of the template's refuses: wrapping it would hand it to the
/// re-vendor. hermetic-ch's `CLAUDE.md` has one.
#[test]
fn migrate_scaffold_refuses_an_owner_section_inside_the_template_s() {
    let c = Corpus::new();
    let (_, claude) = with_old_scaffold(&c);
    let claude = claude.replace(
        "## Before committing",
        "## Ours first\n\nx\n\n## Before committing",
    );
    std::fs::write(c.path().join(".claude/CLAUDE.md"), &claude).unwrap();
    c.git(&["commit", "-q", "-am", "edit: our section"]);
    let (ok, out) = c.run(&["migrate", "scaffold"]);
    assert!(!ok, "{out}");
    assert!(out.contains("`## Ours first`"), "{out}");
    assert!(out.contains("Nothing was written"), "{out}");
    assert!(!c.dirty(), "a refused migration wrote to the tree");
}

// ── identifier locations ──────────────────────────────────────────────────────

const ENTRY: &str = ".yidam/catalog/usgs-nwis.md";

/// The entry's last location line: a test adds a location by writing below it.
const LAST_LOCATION: &str =
    "    description: Instantaneous-values service; parameter 00060 is discharge.\n";

/// The streamflow entry with a `doi` and a `pmc` location added, as the measured corpora wrote
/// them before `identifier` existed (RFC-0048 §2).
fn with_retired_locations(c: &Corpus) {
    let text = c.read(ENTRY).replace(
        LAST_LOCATION,
        &format!(
            "{LAST_LOCATION}  - kind: doi\n    value: 10.1167/tvst.8.5.14\n    \
             description: publisher\n  - kind: pmc\n    value: PMC6753881\n    \
             description: full text\n"
        ),
    );
    std::fs::write(c.path().join(ENTRY), text).unwrap();
    c.git(&["commit", "-q", "-am", "catalog: a doi and a pmc"]);
    assert!(!c.gate_is_clean(), "the retired kinds should be reported");
}

#[test]
fn a_dry_run_of_migrate_locations_names_each_location_and_changes_nothing() {
    let c = Corpus::new();
    with_retired_locations(&c);
    let (ok, out) = c.run(&["migrate", "--dry-run", "locations"]);
    assert!(ok, "{out}");
    assert!(out.contains("2 location(s) across 1 entr(ies)"), "{out}");
    assert!(
        out.contains("10.1167/tvst.8.5.14 → doi:10.1167/tvst.8.5.14"),
        "{out}"
    );
    assert!(!c.dirty(), "a dry run wrote to the tree");
}

#[test]
fn migrate_locations_leaves_the_corpus_passing_its_own_gate() {
    let c = Corpus::new();
    with_retired_locations(&c);
    let (ok, out) = c.run(&["migrate", "locations"]);
    assert!(ok, "{out}");
    let text = c.read(ENTRY);
    assert!(
        text.contains("  - kind: identifier\n    value: doi:10.1167/tvst.8.5.14\n"),
        "{text}"
    );
    assert!(
        text.contains("  - kind: identifier\n    value: pmc:PMC6753881\n"),
        "{text}"
    );
    assert!(c.gate_is_clean(), "the migrated corpus does not gate clean");
    assert!(
        out.contains("commit: migrate: doi and pmc catalog locations into identifiers (2 location(s) across 1 file(s))"),
        "{out}"
    );

    // Idempotent, and a second run is not an event: no second record.
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: locations"]);
    let (ok, out) = c.run(&["migrate", "locations"]);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert!(!c.dirty(), "a no-op run wrote to the tree");
}

// ── commit pins ───────────────────────────────────────────────────────────────

const GAGE: &str = ".yidam/corpus/gage/canyon-outlet.yml";

/// The streamflow entry with a `file` location its body dates a read of (RFC-0051 §7), the
/// way the measured corpora wrote reads before `commit` existed. Returns the full commit.
fn with_a_dated_read(c: &Corpus) -> String {
    let full = common::git::out(c.path(), &["rev-parse", "HEAD"]);
    let full = full.trim().to_string();
    let text = c
        .read(ENTRY)
        .replace(
            LAST_LOCATION,
            &format!(
                "{LAST_LOCATION}  - kind: file\n    value: {GAGE}\n    \
                 description: the gage it shapes\n"
            ),
        )
        .replace(
            "# USGS NWIS\n",
            &format!(
                "# USGS NWIS\n\nThe gage node was read at commit {}.\n",
                &full[..8]
            ),
        );
    std::fs::write(c.path().join(ENTRY), text).unwrap();
    c.git(&["commit", "-q", "-am", "catalog: a dated read"]);
    full
}

#[test]
fn a_dry_run_of_migrate_pins_names_the_full_commit_and_changes_nothing() {
    let c = Corpus::new();
    let full = with_a_dated_read(&c);
    let (ok, out) = c.run(&["migrate", "--dry-run", "pins"]);
    assert!(ok, "{out}");
    assert!(out.contains("1 location(s) across 1 entr(ies)"), "{out}");
    assert!(out.contains(&format!("commit: {full}")), "{out}");
    assert!(!c.dirty(), "a dry run wrote to the tree");
}

#[test]
fn migrate_pins_writes_the_pin_below_its_value_and_leaves_the_prose() {
    let c = Corpus::new();
    let full = with_a_dated_read(&c);
    let before = c.read(ENTRY);
    let (ok, out) = c.run(&["migrate", "pins"]);
    assert!(ok, "{out}");
    let text = c.read(ENTRY);
    assert!(
        text.contains(&format!(
            "    value: {GAGE}\n    commit: {full}\n    description:"
        )),
        "{text}"
    );
    assert_eq!(
        text.replace(&format!("    commit: {full}\n"), ""),
        before,
        "the pin is the only change"
    );
    assert!(c.gate_is_clean(), "the pinned corpus does not gate clean");
    assert!(
        out.contains("commit: migrate: reads dated in catalog prose into commit pins (1 pin(s) across 1 file(s))"),
        "{out}"
    );

    // Idempotent: the pinned location is no longer a candidate, and no second record.
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "migrate: pins"]);
    let (ok, out) = c.run(&["migrate", "pins"]);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert!(!c.dirty(), "a no-op run wrote to the tree");
}

#[test]
fn a_read_dated_at_a_commit_that_lacks_the_file_is_listed_and_not_pinned() {
    let c = Corpus::new();
    let full = with_a_dated_read(&c);
    // The read is dated before the file it names existed.
    let text = c
        .read(ENTRY)
        .replace(&format!("    value: {GAGE}\n"), "    value: later.txt\n");
    std::fs::write(c.path().join(ENTRY), text).unwrap();
    std::fs::write(c.path().join("later.txt"), "x\n").unwrap();
    c.git(&["add", "-A"]);
    c.git(&["commit", "-q", "-m", "catalog: a file added later"]);
    let (ok, out) = c.run(&["migrate", "pins"]);
    assert!(ok, "{out}");
    assert!(out.contains("Nothing to migrate"), "{out}");
    assert!(
        out.contains(&format!("not in this repository at {}", &full[..8])),
        "{out}"
    );
    assert!(!c.dirty(), "an unpinnable read wrote to the tree");
}
