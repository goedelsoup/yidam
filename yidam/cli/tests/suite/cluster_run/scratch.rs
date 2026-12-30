//! What a command leaves of its scratch clone: no git still running in it, and no silence about
//! a directory that would not go (#3068).

use super::*;
use std::os::unix::fs::PermissionsExt as _;

/// Add `lines` to the global git config the binary's git reads.
fn configure(c: &Cluster, lines: &str) {
    let file = c.work.path().join("gitconfig");
    let had = std::fs::read_to_string(&file).unwrap();
    std::fs::write(file, format!("{had}{lines}")).unwrap();
}

/// The command line of every git process started while `run` ran, children included.
fn started(c: &Cluster, run: impl FnOnce()) -> Vec<String> {
    // The remote tidies itself after a push, which is its own business and not a clone's.
    git(&c.remote(), &["config", "receive.autogc", "false"]);
    let trace = c.work.path().join("trace");
    configure(
        c,
        &format!("[trace2]\n\tnormalTarget = {}\n", trace.display()),
    );
    run();
    std::fs::read_to_string(trace)
        .unwrap()
        .lines()
        .filter_map(|l| l.split_once(" start ").map(|(_, argv)| argv.to_string()))
        .collect()
}

/// `fetches` ran, and git tidied after none of them.
fn assert_waited_for(ran: &[String], fetches: &[&str]) {
    let fetched: Vec<&String> = ran.iter().filter(|l| l.contains(" fetch -q ")).collect();
    assert_eq!(fetched.len(), fetches.len(), "{ran:#?}");
    for (at, wanted) in fetched.iter().zip(fetches) {
        assert!(at.contains(wanted), "{at} is not the fetch of {wanted}");
    }
    let tidied: Vec<&String> = ran
        .iter()
        .filter(|l| l.contains(" maintenance run") || l.contains(" gc "))
        .collect();
    assert!(tidied.is_empty(), "{tidied:#?}");
}

#[test]
fn a_landing_leaves_no_git_running_in_its_clone() {
    let c = Cluster::new();
    let pin = c.pin();
    let step = c.step("travel-tier", s(&pin["bundle"]));
    let ran = started(&c, || {
        c.land(&step);
    });
    // The step's bundle, the target's tip, and the branch again for the next pin.
    let main = "+refs/heads/main:refs/remotes/origin/main";
    assert_waited_for(&ran, &["in.bundle", main, main]);
}

#[test]
fn an_admission_leaves_no_git_running_in_its_clone() {
    let c = Cluster::new();
    // A proposal branch for the fetch to bring.
    git(
        &c.remote(),
        &["update-ref", "refs/heads/propose/x", &c.main_tip()],
    );
    let ran = started(&c, || {
        c.admit();
    });
    assert_waited_for(&ran, &["+refs/heads/propose/*:refs/heads/propose/*"]);
}

/// The clone holds a directory nobody may write in, so it cannot be removed. The command's answer
/// stands, and it names what it left.
#[test]
fn a_scratch_directory_that_will_not_go_is_named() {
    let c = Cluster::new();
    let hooks = c.work.path().join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("post-checkout");
    let marker = c.work.path().join("locked");
    let body = format!(
        "#!/bin/sh\nmkdir .git/held && touch .git/held/file && chmod 555 .git/held\n\
         echo \"$PWD/.git/held\" > '{}'\n",
        marker.display()
    );
    std::fs::write(&hook, body).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    configure(&c, &format!("[core]\n\thooksPath = {}\n", hooks.display()));

    let remote = c.remote().display().to_string();
    let (stdout, stderr, code) = c.yidam(&["cluster", "admit", "--remote", &remote]);
    let held = std::fs::read_to_string(&marker).expect("the fault was never made");
    let held = PathBuf::from(held.trim());
    std::fs::set_permissions(&held, std::fs::Permissions::from_mode(0o755)).unwrap();
    // `<scratch>/corpus/.git/held`
    let scratch = held.ancestors().nth(3).unwrap();
    std::fs::remove_dir_all(scratch).unwrap();

    assert_eq!(code, 0, "{stdout}{stderr}");
    let name = scratch.file_name().unwrap().to_str().unwrap();
    assert!(
        stderr
            .lines()
            .any(|l| l.contains(name) && l.contains("was not removed")),
        "{stderr}"
    );
}
