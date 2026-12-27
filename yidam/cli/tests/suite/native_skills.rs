//! `yidam regen native-skills`: a corpus's built skills under `.agents/skills/` (#2562).
//!
//! Every case runs the binary over a copy of `examples/streamflow` with the README that
//! `yidam migrate scaffold --entry native-skills` writes.

use std::path::Path;

use crate::common;
use crate::migrate::Corpus;

const README: &str = ".agents/skills/README.md";
const ENTRY: &str = ".agents/skills/triage/SKILL.md";
const ASK: [&str; 4] = ["migrate", "scaffold", "--entry", "native-skills"];
const REGEN: [&str; 2] = ["regen", "native-skills"];

fn skill(name: &str, status: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: \"Sort: what arrived.\"\nstatus: {status}\n---\n\n\
         Read [the notes](notes/a.md) first.\n"
    )
}

fn write(c: &Corpus, rel: &str, text: &str) {
    let path = c.path().join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(c: &Corpus) {
    c.git(&["add", "-A"]);
    c.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "scaffold: the skills",
    ]);
}

fn ok(c: &Corpus, args: &[&str]) -> String {
    let (ok, out) = c.run(args);
    assert!(ok, "{args:?}: {out}");
    out
}

/// Whether `regen native-skills --check` passes.
fn current(c: &Corpus) -> bool {
    c.run(&["regen", "native-skills", "--check"]).0
}

/// A corpus with one built skill, `triage`, and the entries turned on, written and committed.
fn listed() -> Corpus {
    let c = Corpus::new();
    write(&c, ".yidam/skills/triage.md", &skill("triage", "built"));
    ok(&c, &ASK);
    ok(&c, &REGEN);
    commit(&c);
    c
}

fn exists(c: &Corpus, rel: &str) -> bool {
    c.path().join(rel).symlink_metadata().is_ok()
}

/// Nothing is written until the README is asked for, the migration is idempotent, and so is
/// the regeneration.
#[test]
fn entries_are_written_only_once_asked_for_and_then_settle() {
    let c = Corpus::new();
    write(&c, ".yidam/skills/triage.md", &skill("triage", "built"));
    commit(&c);
    ok(&c, &REGEN);
    assert!(!exists(&c, ".agents"));
    assert!(ok(&c, &["native-skills"]).contains("--entry native-skills"));

    assert!(ok(&c, &ASK).contains("yidam regen native-skills"));
    assert!(!current(&c), "an unwritten entry is not called stale");
    assert!(!exists(&c, ENTRY), "`--check` wrote");
    assert!(ok(&c, &["native-skills"]).contains("| triage | [yes](triage/SKILL.md) |"));
    assert!(!exists(&c, ENTRY), "the report command wrote");
    ok(&c, &REGEN);
    assert!(current(&c));
    commit(&c);

    ok(&c, &REGEN);
    assert!(ok(&c, &ASK).contains(".agents/skills/README.md  already in place"));
    assert!(!c.dirty(), "a second run wrote to the tree");
}

/// The entry holds a name and a description a selector can read, and leads to the text the MCP
/// prompt of the same name answers with.
#[test]
fn the_entry_and_the_prompt_lead_to_one_procedure() {
    let c = listed();
    let entry = c.read(ENTRY);
    let header = entry.split("---\n").nth(1).unwrap();
    let field = |key: &str| {
        let line = header.lines().find_map(|l| l.strip_prefix(key));
        line.unwrap_or_else(|| panic!("no {key} in {header}"))
    };
    assert_eq!(field("name: "), "triage");
    // Quoted, since the colon in it would otherwise end the entry's header for a YAML reader.
    assert_eq!(field("description: "), "\"Sort: what arrived.\"");
    assert!(!entry.contains("the notes"), "a second copy:\n{entry}");

    let link = entry.split("](").nth(1).unwrap().split(')').next().unwrap();
    let source = c.path().join(ENTRY).parent().unwrap().join(link);
    let procedure = std::fs::read_to_string(source).unwrap();

    let mut client = crate::mcp_serve::McpClient::spawn(c.path());
    client.request(
        "initialize",
        serde_json::json!({"protocolVersion": "2025-06-18"}),
    );
    client.notify("notifications/initialized");
    let got = client.request("prompts/get", serde_json::json!({"name": "triage"}));
    assert_eq!(got["messages"][0]["content"]["text"], procedure.as_str());
}

/// A stub, a skill that says nothing and one with no description are listed with why, and get
/// no entry. One demoted to a stub loses the entry it had.
#[test]
fn a_skill_nobody_can_follow_is_not_offered() {
    let c = listed();
    write(&c, ".yidam/skills/later.md", &skill("later", "stub"));
    write(
        &c,
        ".yidam/skills/quiet.md",
        "---\nname: quiet\n---\n\nDo.\n",
    );
    write(
        &c,
        ".yidam/skills/bare.md",
        "---\nname: bare\nstatus: built\n---\n\nDo.\n",
    );
    write(&c, ".yidam/skills/triage.md", &skill("triage", "stub"));
    ok(&c, &REGEN);
    for name in ["later", "quiet", "bare", "triage"] {
        assert!(!exists(&c, &format!(".agents/skills/{name}")), "{name}");
    }
    let readme = c.read(README);
    assert!(
        readme.contains("| later | no: `status: stub` |"),
        "{readme}"
    );
    assert!(
        readme.contains("| quiet | no: states no `status:` |"),
        "{readme}"
    );
    assert!(
        readme.contains("| bare | no: states no `description:` |"),
        "{readme}"
    );
}

/// A rename moves the entry, a deletion removes it, and an owner's file beside it stays.
#[test]
fn an_entry_follows_its_skill() {
    let c = listed();
    std::fs::remove_file(c.path().join(".yidam/skills/triage.md")).unwrap();
    write(&c, ".yidam/skills/sorting.md", &skill("sorting", "built"));
    write(&c, ".agents/skills/triage/notes.txt", "mine\n");
    commit(&c);
    assert!(!current(&c));
    let out = ok(&c, &["regen", "native-skills", "--commit"]);
    assert!(out.contains("committed"), "{out}");
    assert!(!c.dirty(), "the commit left something behind");
    assert!(!exists(&c, ENTRY));
    assert_eq!(c.read(".agents/skills/triage/notes.txt"), "mine\n");
    assert!(exists(&c, ".agents/skills/sorting/SKILL.md"));

    // Folded into the commit that deleted the skill, the removal is in that commit.
    std::fs::remove_file(c.path().join(".yidam/skills/sorting.md")).unwrap();
    commit(&c);
    ok(&c, &["regen", "--fold"]);
    assert!(!exists(&c, ".agents/skills/sorting"));
    assert!(!c.dirty(), "the fold left something behind");
    assert!(current(&c));
}

/// Reached through a link, the root is spelled one way and git's another, and an entry not yet
/// written or already removed cannot be resolved to settle it.
#[cfg(unix)]
#[test]
fn a_commit_names_the_entries_whichever_way_the_root_is_spelled() {
    let c = listed();
    std::fs::remove_file(c.path().join(".yidam/skills/triage.md")).unwrap();
    write(&c, ".yidam/skills/sorting.md", &skill("sorting", "built"));
    commit(&c);
    let away = tempfile::tempdir().unwrap();
    let link = away.path().join("link");
    std::os::unix::fs::symlink(c.path(), &link).unwrap();
    let link = link.to_str().unwrap();
    ok(&c, &["regen", "native-skills", "--commit", "--root", link]);
    assert!(!c.dirty(), "the commit left something behind");
    assert!(!exists(&c, ENTRY));
}

/// An owner's skill of the same name is reported and never written, however it is laid out:
/// its own `SKILL.md`, a folder without one, another folder that declares the name, and an
/// entry whose marker the owner removed.
#[test]
fn an_owners_skill_is_a_conflict_and_is_left() {
    let mine = "---\nname: triage\ndescription: Mine.\n---\n\nMine.\n";
    for rel in [
        ENTRY,
        ".agents/skills/triage/run.sh",
        ".agents/skills/Triage/SKILL.md",
        ".agents/skills/mine/SKILL.md",
        ".agents/skills/group/mine/SKILL.md",
        ".agents/skills/shout/SKILL.md",
    ] {
        let c = Corpus::new();
        write(&c, ".yidam/skills/triage.md", &skill("triage", "built"));
        // A name that differs only in case is the same folder on some machines.
        let mine = if rel.contains("shout") {
            mine.replace("triage", "TRIAGE")
        } else {
            mine.to_string()
        };
        write(&c, rel, &mine);
        ok(&c, &ASK);
        ok(&c, &REGEN);
        assert_eq!(c.read(rel), mine, "{rel}");
        let readme = c.read(README);
        assert!(readme.contains("| triage | conflict: "), "{rel}: {readme}");
        assert!(readme.contains("1 in conflict"), "{rel}: {readme}");
        assert!(
            rel == ENTRY || !c.read(ENTRY).contains("yidam:native"),
            "{rel}"
        );
        assert!(current(&c), "{rel}: a conflict is not staleness");
    }

    let c = listed();
    let taken: String = c
        .read(ENTRY)
        .lines()
        .filter(|l| !l.starts_with("<!--"))
        .map(|l| format!("{l}\n"))
        .collect();
    write(&c, ENTRY, &taken);
    std::fs::remove_file(c.path().join(".yidam/skills/triage.md")).unwrap();
    ok(&c, &REGEN);
    assert_eq!(c.read(ENTRY), taken);
}

/// Nothing is written or removed through a link: a linked entry, folder or skills directory may
/// be another repository's.
#[cfg(unix)]
#[test]
fn nothing_is_written_through_a_link() {
    use std::os::unix::fs::symlink;
    let away = tempfile::tempdir().unwrap();
    let theirs = "<!-- yidam:native-skill triage -->\ntheirs\n";
    let file = away.path().join("SKILL.md");
    std::fs::write(&file, theirs).unwrap();
    let place = |c: &Corpus, linked: &str, to: &Path| {
        let path = c.path().join(linked);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(to, path).unwrap();
    };
    for (linked, to) in [
        (ENTRY, file.as_path()),
        (".agents/skills/triage", away.path()),
    ] {
        let c = Corpus::new();
        write(&c, ".yidam/skills/triage.md", &skill("triage", "built"));
        place(&c, linked, to);
        ok(&c, &ASK);
        ok(&c, &REGEN);
        assert!(c.read(README).contains("| triage | conflict: "), "{linked}");
        std::fs::remove_file(c.path().join(".yidam/skills/triage.md")).unwrap();
        ok(&c, &REGEN);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs, "{linked}");
    }

    let c = Corpus::new();
    write(&c, ".yidam/skills/triage.md", &skill("triage", "built"));
    let shared = tempfile::tempdir().unwrap();
    place(&c, ".agents/skills", shared.path());
    std::fs::write(
        shared.path().join("README.md"),
        "<!-- REGEN: yidam native-skills -->\n<!-- /REGEN -->\n",
    )
    .unwrap();
    assert!(ok(&c, &REGEN).contains("is a symlink"));
    assert!(!shared.path().join("triage").exists());
}

/// A skill the plugin also has is offered, and the clash is named. One under a private path is
/// counted, and neither its name nor its description leaves that path.
#[test]
fn a_plugin_clash_is_named_and_a_private_skill_is_not() {
    let c = listed();
    let shared = skill("running-a-round", "built");
    write(&c, ".yidam/skills/running-a-round.md", &shared);
    write(&c, ".yidam/private-paths", ".yidam/skills/triage.md\n");
    ok(&c, &REGEN);
    let readme = c.read(README);
    assert!(
        readme.contains("the yidam plugin has a skill of this name"),
        "{readme}"
    );
    assert!(exists(&c, ".agents/skills/running-a-round/SKILL.md"));
    assert!(readme.contains("1 under a private path"), "{readme}");
    assert!(!readme.contains("triage"), "{readme}");
    assert!(!exists(&c, ENTRY));
}

/// `phase settle --merge` takes a refreshed entry for a refreshed block, a removed one
/// included, and does not call either somebody's work in progress.
#[test]
fn settling_a_phase_carries_the_entries() {
    let c = listed();
    c.git(&["branch", "-M", "main"]);
    ok(
        &c,
        &["phase", "start", "sorting", "--type", "Investigation"],
    );
    c.git(&["switch", "-q", "phase/sorting"]);
    std::fs::remove_file(c.path().join(".yidam/skills/triage.md")).unwrap();
    write(&c, ".yidam/skills/sorting.md", &skill("sorting", "built"));
    commit(&c);
    let said = ok(&c, &["phase", "settle"]);
    let staged = said.lines().find(|l| l.contains("staged for")).unwrap();
    assert!(staged.contains(ENTRY), "the removal is not named: {staged}");
    assert!(
        staged.contains(".agents/skills/sorting/SKILL.md"),
        "{staged}"
    );
    ok(&c, &["phase", "settle", "--merge"]);
    assert!(!c.dirty());
    let tracked = common::git::out(c.path(), &["ls-tree", "-r", "--name-only", "main"]);
    assert!(
        tracked.contains(".agents/skills/sorting/SKILL.md"),
        "{tracked}"
    );
    assert!(!tracked.contains(ENTRY), "{tracked}");
}

/// A native skill entry staged by hand is somebody's text, and the refresh of the same entry is
/// not (#2893).
#[test]
fn settling_a_phase_refuses_an_entry_edited_by_hand() {
    let c = listed();
    c.git(&["branch", "-M", "main"]);
    ok(
        &c,
        &["phase", "start", "sorting", "--type", "Investigation"],
    );
    c.git(&["switch", "-q", "phase/sorting"]);
    // The skill's description moves, so its entry is stale.
    let moved = skill("triage", "built").replace("what arrived", "what came");
    write(&c, ".yidam/skills/triage.md", &moved);
    commit(&c);
    ok(&c, &["phase", "settle"]);
    let refreshed = c.read(ENTRY);
    assert!(refreshed.contains("what came"), "{refreshed}");

    write(&c, ENTRY, &format!("{refreshed}\nPersonal prose.\n"));
    c.git(&["add", ENTRY]);
    let (merged, said) = c.run(&["phase", "settle", "--merge"]);
    assert!(!merged, "{said}");
    assert!(said.contains(ENTRY), "{said}");

    write(&c, ENTRY, &refreshed);
    c.git(&["add", ENTRY]);
    ok(&c, &["phase", "settle", "--merge"]);
    let landed = common::git::out(c.path(), &["show", &format!("main:{ENTRY}")]);
    assert_eq!(landed.trim(), refreshed.trim());
}

/// An entry `regen` wrote is not a phase's work: one that holds nothing else is not ready (#2852).
#[test]
fn a_phase_that_only_refreshed_an_entry_is_not_ready() {
    let c = Corpus::new();
    write(&c, ".yidam/skills/triage.md", &skill("triage", "built"));
    ok(&c, &ASK);
    commit(&c);
    c.git(&["branch", "-M", "main"]);
    ok(
        &c,
        &["phase", "start", "sorting", "--type", "Investigation"],
    );
    c.git(&["switch", "-q", "phase/sorting"]);
    ok(&c, &REGEN);
    commit(&c);
    let changed = common::git::out(c.path(), &["diff", "--name-only", "main", "HEAD"]);
    assert!(changed.contains(ENTRY), "{changed}");
    let said = ok(&c, &["phase", "settle"]);
    assert!(said.contains("touching 0 file(s)"), "{said}");
    assert!(
        said.contains("Nothing here is this phase's own work"),
        "{said}"
    );
}
