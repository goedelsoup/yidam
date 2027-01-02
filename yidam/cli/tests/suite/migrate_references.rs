//! `yidam migrate class`, `split` and `merge` leave no reference to an old path that `lint`
//! reports (#3461).
//!
//! Each runs over a copy of the example corpus with one reference of each kind in it, and reads
//! `lint` on both sides. [`crate::rename_references`] holds every form a reference is written in:
//! a migration reads them with the same readers. What is held here is what only a migration does.
//! It moves many nodes at once, two of which may name each other, and it takes a class with them.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::migrate::Corpus;
use crate::migrate_reclass::with_nested_nodes;
use crate::migrate_restructure::{refused, write};

const CONCEPT: &str = ".yidam/corpus/concept/hydropeaking.yml";
const OUTLET: &str = "gage/canyon-outlet";
const BRIDGE: &str = "gage/valley-bridge";

/// The checks that read a reference that is not an edge.
const CHECKS: [&str; 6] = [
    "broken-prose-link",
    "broken-object-link",
    "local-citation-unresolved",
    "local-citation-span-drift",
    "reference-unresolved",
    "dangling-edge",
];

/// What each command calls the class that `canyon-outlet` ends in.
pub(crate) const COMMANDS: [(&[&str], &str); 3] = [
    (&["class", "gage", "station"], "station"),
    (&["split", "gage", "outlet", "canyon-outlet"], "outlet"),
    (&["merge", "gage", "station"], "station"),
];

pub(crate) fn put(c: &Corpus, file: &str, text: &str) {
    std::fs::create_dir_all(c.path().join(file).parent().unwrap()).unwrap();
    write(c, file, text);
}

pub(crate) fn commit(c: &Corpus) {
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "establish: what a migration starts from"]);
}

/// The example, and for a merge a class like `gage` with one node of its own.
pub(crate) fn corpus(args: &[&str]) -> Corpus {
    let c = Corpus::new();
    if args[0] == "merge" {
        let class = c.read(".yidam/corpus/gage.ont.yml");
        put(
            &c,
            ".yidam/corpus/station.ont.yml",
            &class.replace("class: gage", "class: station"),
        );
        let node = c.read(&format!(".yidam/corpus/{BRIDGE}.yml"));
        let node = node
            .replace("class: gage", "class: station")
            .replace("../gage.ont.yml", "../station.ont.yml");
        put(&c, ".yidam/corpus/station/upper-bridge.yml", &node);
        let reach = c.read(".yidam/corpus/reach.ont.yml");
        let both = reach.replace("    target: gage\n", "    target: station\n");
        assert_ne!(reach, both, "the fixture drifted");
        // An edge at each, so that neither class has links that only it licenses.
        let item = both
            .split("  - relationship: ")
            .find(|i| i.contains("target: station"));
        let item = item.unwrap().trim_end();
        let gage = item.replace("target: station", "target: gage");
        let text = reach.trim_end().replace(
            &format!("  - relationship: {}", gage),
            &format!("  - relationship: {gage}\n  - relationship: {item}"),
        );
        put(&c, ".yidam/corpus/reach.ont.yml", &format!("{text}\n"));
    }
    c
}

/// How many findings each of [`CHECKS`] has.
fn findings(c: &Corpus) -> BTreeMap<String, usize> {
    let (_, out) = c.run(&["lint", "--format", "json"]);
    let report = json(&out);
    let checks = report["checks"].as_array().unwrap().iter();
    checks
        .map(|check| {
            let count = check["violations"].as_array().unwrap().len();
            (check["id"].as_str().unwrap().to_string(), count)
        })
        .filter(|(id, n)| *n > 0 && CHECKS.contains(&id.as_str()))
        .collect()
}

/// The report at the start of `out`, which may have a line of `lint`'s after it.
pub(crate) fn json(out: &str) -> Value {
    let mut read = serde_json::Deserializer::from_str(out).into_iter::<Value>();
    read.next()
        .unwrap()
        .unwrap_or_else(|e| panic!("{e}: {out}"))
}

/// Run one migration over what `c` holds, committed, and give its report.
#[track_caller]
pub(crate) fn migrate(c: &Corpus, args: &[&str]) -> Value {
    if c.dirty() {
        commit(c);
    }
    let (ok, out) = c.run(&[&["migrate", "--format", "json"], args].concat());
    assert!(ok, "{args:?}: {out}");
    json(&out)
}

/// `file:line` of each line the report says was left.
pub(crate) fn left(report: &Value) -> Vec<String> {
    let lines = report["unhandled"].as_array().unwrap().iter();
    lines
        .map(|u| format!("{}:{}", u["file"].as_str().unwrap(), u["line"]))
        .collect()
}

/// One reference of each kind at `canyon-outlet`, in each place a migration may edit.
const PLACES: [(&str, &str); 4] = [
    (
        ".yidam/decisions/of-the-outlet.yml",
        "id: of-the-outlet\nsummary: |\n  Of [it](../corpus/gage/canyon-outlet.yml).\n",
    ),
    (
        "docs/of-the-outlet.md",
        "# It\r\n\r\n[a](../.yidam/corpus/gage/canyon-outlet.yml#notes) and \
         [b](<../.yidam/corpus/gage/canyon-outlet.yml> \"T\")\r\n",
    ),
    (
        "NOTES.md",
        "# Notes\n\n[it](.yidam/corpus/gage/canyon-outlet.yml)",
    ),
    (
        ".yidam/skills/read.md",
        "---\nname: read\ndescription: d\n---\n\n[it](../corpus/gage/canyon-outlet.yml)\n",
    ),
];

const ENTRIES: &str =
    "cites:\n  - node: \"gage/canyon-outlet.yml\" # by file\n    span: The station \
                       at the downstream end\n    tag: verified\n  - package: sibling\n    node: \
                       gage/canyon-outlet\n    commit: abc1234\n    tag: verified\n    span: x\n\
                       references: [gage/canyon-outlet, 'node/gage/canyon-outlet', \
                       concept/low-flow, gage/canyon-outlet@abc1234]\n";

/// Run one command over each kind of reference, and hold that each names the new path, that every
/// other byte stays, and that nothing is left to do.
#[track_caller]
fn follows_every_reference((args, class): (&[&str], &str)) {
    let c = corpus(args);
    for (file, text) in PLACES {
        put(&c, file, text);
    }
    let node = format!("{}{ENTRIES}", c.read(CONCEPT));
    put(&c, CONCEPT, &node);
    commit(&c);
    let before = findings(&c);

    let report = migrate(&c, args);
    assert_eq!(findings(&c), before, "{report:#}");
    let new = format!("{class}/canyon-outlet");
    for (file, text) in PLACES {
        assert_eq!(c.read(file), text.replace(OUTLET, &new), "{file}");
    }
    let entries = ENTRIES.replace(OUTLET, &new);
    // Another corpus's node, and a node as it was at a commit, have the name they had.
    let entries = entries
        .replace(
            &format!("sibling\n    node: {new}"),
            &format!("sibling\n    node: {OUTLET}"),
        )
        .replace(&format!("{new}@abc1234"), &format!("{OUTLET}@abc1234"));
    assert!(c.read(CONCEPT).ends_with(&entries), "{}", c.read(CONCEPT));
    let lines = left(&report);
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("outlet") || l.contains("NOTES") || l.contains("skills")),
        "{lines:?}"
    );

    // Each file it edited is in the record, and in the line that stages them.
    let record = c.read(report["record"].as_str().unwrap());
    let staged = report["to_stage"].to_string();
    for (file, _) in PLACES {
        assert!(
            record.contains(&format!("- {file}\n")),
            "{file} in {record}"
        );
        let dir = file.rsplit_once('/').map_or(file, |(dir, _)| dir);
        assert!(staged.contains(dir), "{file} in {staged}");
    }
}

#[test]
fn journey_smoke_migrate_class_follows_every_reference() {
    follows_every_reference(COMMANDS[0]);
}

#[test]
fn journey_smoke_migrate_split_follows_every_reference() {
    follows_every_reference(COMMANDS[1]);
}

#[test]
fn journey_smoke_migrate_merge_follows_every_reference() {
    follows_every_reference(COMMANDS[2]);
}

/// Two nodes of one class name each other in every way, and the span of a citation quotes a
/// sentence whose own link changes. Both move in a class rename and in a merge, and one in a split.
#[test]
fn two_nodes_that_name_each_other_still_do() {
    for (args, class) in COMMANDS {
        let c = corpus(args);
        let of = |id: &str| format!(".yidam/corpus/{id}.yml");
        let said =
            "Read beside [the other](./valley-bridge.yml) and [this](../gage/valley-bridge.yml).";
        let outlet = c.read(&of(OUTLET)).replace(
            "  The station at the downstream end",
            &format!("  {said}\n  The station at the downstream end"),
        );
        let outlet = format!("{outlet}references:\n  - {BRIDGE} # the other\n");
        put(&c, &of(OUTLET), &outlet);
        let bridge = format!(
            "{}cites:\n  - span: \"{said}\"\n    tag: verified\n    node: {OUTLET}\n",
            c.read(&of(BRIDGE))
        );
        put(&c, &of(BRIDGE), &bridge);
        commit(&c);
        let before = findings(&c);

        let report = migrate(&c, args);
        assert_eq!(findings(&c), before, "{args:?}: {report:#}");
        let both = args[0] != "split";
        let other = if both { class } else { "gage" };
        let now = c.read(&of(&format!("{class}/canyon-outlet")));
        let beside = match both {
            true => "./valley-bridge.yml".to_string(),
            false => "../gage/valley-bridge.yml".to_string(),
        };
        let said =
            format!("Read beside [the other]({beside}) and [this](../{other}/valley-bridge.yml).");
        assert!(now.contains(&said), "{args:?}: {now}");
        assert!(
            now.contains(&format!("  - {other}/valley-bridge # the other\n")),
            "{now}"
        );
        let citing = c.read(&of(&format!("{other}/valley-bridge")));
        let want =
            format!("span: \"{said}\"\n    tag: verified\n    node: {class}/canyon-outlet\n");
        assert!(citing.contains(&want), "{args:?}: {citing}");
    }
}

/// A record that another one holds as it was written is not edited, and neither is a file in a
/// region the repository declares, a node in one among them. The plan names each line.
#[test]
fn a_record_and_a_region_are_named_and_stay() {
    let link = "# One\n\nOf [it](../../corpus/gage/canyon-outlet.yml).\n";
    let kept = [
        (
            ".yidam/constitution/one.md",
            "# One\n\nOf [it](../corpus/gage/canyon-outlet.yml).\n",
        ),
        (
            ".yidam/migrations/one.yml",
            "operation: promote\nsummary: |\n  See [it](../corpus/gage/canyon-outlet.yml).\n",
        ),
        (".yidam/sangha/commitments/one.md", link),
        (".yidam/sangha/positions/one.md", link),
        (".yidam/sangha/resolutions/one.md", link),
        (
            "docs/site/one.md",
            "\n\n[it](../../.yidam/corpus/gage/canyon-outlet.yml)\n",
        ),
    ];
    for (args, _) in COMMANDS {
        let c = corpus(args);
        for (file, text) in kept {
            put(&c, file, text);
        }
        put(
            &c,
            ".yidam/authorship.yml",
            &format!(
                "generated:\n  - path: docs/site\n    by: make site\nimported:\n  \
                      - path: {CONCEPT}\n    from: a sibling\n"
            ),
        );
        let node = format!("{}references:\n  - {OUTLET}\n", c.read(CONCEPT));
        put(&c, CONCEPT, &node);
        commit(&c);

        let (_, dry) = c.run(&[&["migrate", "--dry-run"], args].concat());
        for said in [
            "5 reference(s) NOT rewritten, in a record that stays as it was written:",
            "2 reference(s) NOT rewritten, in a region `.yidam/authorship.yml` says is not yours:",
        ] {
            assert!(dry.contains(said), "{said} in {dry}");
        }
        let report = migrate(&c, args);
        let lines = left(&report);
        for (file, text) in kept {
            assert_eq!(c.read(file), text, "{args:?}: {file}");
            assert!(lines.contains(&format!("{file}:3")), "{file}: {lines:?}");
        }
        assert_eq!(c.read(CONCEPT), node, "{args:?}");
        let at = format!("{CONCEPT}:{}", node.lines().count());
        assert!(lines.contains(&at), "{at}: {lines:?}");
    }
}

/// `--dry-run` has every edit in it, and leaves the tree as it was.
#[test]
fn a_dry_run_shows_each_reference_and_writes_nothing() {
    for (args, class) in COMMANDS {
        let c = corpus(args);
        for (file, text) in PLACES {
            put(&c, file, text);
        }
        let node = format!("{}{ENTRIES}", c.read(CONCEPT));
        put(&c, CONCEPT, &node);
        commit(&c);
        let (ok, dry) = c.run(&[&["migrate", "--dry-run"], args].concat());
        assert!(ok, "{dry}");
        assert!(!c.dirty(), "a dry run wrote");
        let at = node.lines().position(|l| l.starts_with("references:"));
        let at = at.unwrap() + 1;
        for line in [
            format!("  NOTES.md:3  .yidam/corpus/{OUTLET}.yml → .yidam/corpus/{class}/canyon-outlet.yml\n"),
            format!("  docs/of-the-outlet.md:3  ../.yidam/corpus/{OUTLET}.yml → "),
            format!("  {CONCEPT}:{at}  node/{OUTLET} → node/{class}/canyon-outlet\n"),
        ] {
            assert!(dry.contains(&line), "{args:?}: {line} in {dry}");
        }
    }
}

/// An entry the command cannot place refuses the whole migration, and nothing is written.
#[test]
fn a_reference_it_cannot_place_refuses_the_migration() {
    for (args, _) in COMMANDS {
        let c = corpus(args);
        let node = c.read(CONCEPT);
        let at = node.lines().count() + 3;
        let cites = format!("cites:\n  - node: >-\n      {OUTLET}\n    span: The station\n");
        put(&c, CONCEPT, &format!("{node}{cites}"));
        commit(&c);
        let why = format!("{CONCEPT}:{at}: the `cites:` entry naming `{OUTLET}`");
        refused(&c, &[&["migrate"], args].concat(), &why);
    }
}

/// A link to the class file follows a class rename. So does one to the class's directory, or to one
/// below it, where the directory moves whole.
#[test]
fn a_class_rename_takes_its_file_and_its_directories_along() {
    let c = Corpus::new();
    with_nested_nodes(&c);
    let page = "# Sites\n\n[class](.yidam/corpus/site.ont.yml), [all](.yidam/corpus/site/), \
                [all](./.yidam/corpus/site), [north](.yidam/corpus/site/north/) and \
                [other](.yidam/corpus/gage/).\n";
    put(&c, "SITES.md", page);
    let report = migrate(&c, &["class", "site", "place"]);
    assert_eq!(c.read("SITES.md"), page.replace("/site", "/place"));
    assert_eq!(findings(&c), BTreeMap::new(), "{report:#}");
    assert!(
        !left(&report).iter().any(|l| l.contains("SITES")),
        "{report:#}"
    );
}

/// A node below its class is named in `references:` by its last two segments, and keeps them. Its
/// whole id is in a citation and a link.
#[test]
fn a_nested_node_keeps_its_short_id() {
    for (args, class) in [
        (&["class", "site", "place"][..], "place"),
        (&["split", "site", "place", "north/weir"], "place"),
    ] {
        let c = Corpus::new();
        with_nested_nodes(&c);
        let more = "cites:\n  - node: site/north/weir\n    span: A weir.\n    tag: verified\n\
                    references:\n  - north/weir\n  - node/south/weir\n";
        put(&c, CONCEPT, &format!("{}{more}", c.read(CONCEPT)));
        put(&c, "A.md", "[it](.yidam/corpus/site/north/weir.yml)\n");
        commit(&c);
        let before = findings(&c);
        let report = migrate(&c, args);
        assert_eq!(findings(&c), before, "{args:?}: {report:#}");
        let now = more.replace("site/north", &format!("{class}/north"));
        assert!(c.read(CONCEPT).ends_with(&now), "{}", c.read(CONCEPT));
        assert_eq!(c.read("A.md"), "[it](.yidam/corpus/place/north/weir.yml)\n");
    }
}

/// A merge deletes the class file and empties the directory into one that holds other nodes. What
/// a link to either meant is not known, so it is named and stays.
#[test]
fn a_merge_names_a_link_to_the_class_that_is_gone() {
    let (args, _) = COMMANDS[2];
    let c = corpus(args);
    let page =
        "# Gages\n\n[the class](.yidam/corpus/gage.ont.yml)\n\n[all](.yidam/corpus/gage/)\n\n\
                `.yidam/corpus/gage/*.yml`\n\n[one](.yidam/corpus/gage/canyon-outlet.yml) of \
                [all](.yidam/corpus/gage)\n\n[the other](.yidam/corpus/station.ont.yml)\n";
    put(&c, "GAGES.md", page);
    commit(&c);
    let (_, dry) = c.run(&[&["migrate", "--dry-run"], args].concat());
    let (_, gone) = dry
        .split_once("to a class file or a directory that is gone")
        .expect(&dry);
    for line in [
        "  GAGES.md:3  [the class](.yidam/corpus/gage.ont.yml)\n",
        "  GAGES.md:5  [all](.yidam/corpus/gage/)\n",
        "  GAGES.md:7  `.yidam/corpus/gage/*.yml`\n",
        "  GAGES.md:9  [one](.yidam/corpus/station/canyon-outlet.yml) of [all](.yidam/corpus/gage)\n",
    ] {
        assert!(gone.contains(line), "{line} in {dry}");
    }
    migrate(&c, args);
    let want = page.replace("gage/canyon-outlet", "station/canyon-outlet");
    assert_eq!(c.read("GAGES.md"), want);
}

/// A split copies the class file, and a link in its description is in both copies.
#[test]
fn a_split_follows_a_link_in_both_class_files() {
    let (args, _) = COMMANDS[1];
    let c = corpus(args);
    let file = ".yidam/corpus/gage.ont.yml";
    let class = c.read(file);
    // Below the edges, where the edge that the split declares moves every line down.
    let reach = ".yidam/corpus/reach.ont.yml";
    let text = format!(
        "{}notes: |\n  As [it](gage/canyon-outlet.yml).\n",
        c.read(reach)
    );
    put(&c, reach, &text);
    let linked = class.replace(
        "description: |\n",
        "description: |\n  As at [the outlet](gage/canyon-outlet.yml).\n",
    );
    assert_ne!(class, linked, "the fixture drifted");
    put(&c, file, &linked);
    let report = migrate(&c, args);
    assert_eq!(findings(&c), BTreeMap::new(), "{report:#}");
    for file in [file, ".yidam/corpus/outlet.ont.yml"] {
        let now = c.read(file);
        assert!(
            now.contains("[the outlet](outlet/canyon-outlet.yml)"),
            "{now}"
        );
    }
    let now = c.read(reach);
    assert!(
        now.ends_with("notes: |\n  As [it](outlet/canyon-outlet.yml).\n"),
        "{now}"
    );
}

/// A name that still holds is not named: the file's own, which a migration keeps. One with the old
/// class in it is, in a YAML file and in `docs/` too. A path at a commit is not.
#[test]
fn only_a_name_with_the_old_class_in_it_is_left_to_a_person() {
    for (args, _) in COMMANDS {
        let c = corpus(args);
        put(
            &c,
            "docs/words.md",
            "See canyon-outlet.yml:12.\n\nSee `gage/canyon-outlet.yml`:12.\n\nSee gage/canyon-outlet.\n\n\
             git show 5b66740c2:.yidam/corpus/gage/canyon-outlet.yml\n\n\
             https://example.org/gage/canyon-outlet and sibling::gage/canyon-outlet\n",
        );
        put(
            &c,
            ".yidam/decisions/words.yml",
            "id: words\nsummary: |\n  As gage/canyon-outlet says.\n",
        );
        let report = migrate(&c, args);
        let lines = left(&report);
        let words: Vec<_> = lines.iter().filter(|l| l.contains("words")).collect();
        let want = [
            ".yidam/decisions/words.yml:3",
            "docs/words.md:3",
            "docs/words.md:5",
        ];
        assert_eq!(words, want, "{args:?}: {report:#}");
    }
}
