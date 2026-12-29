//! `cluster land --drafts`: what a server off loopback drafted, landed or refused (#429).
//!
//! The honest drafts here are `yidam propose`'s own commits, made in a clone of the remote with
//! the mapped committer, as a server's scratch clone makes them. The hostile ones are those
//! commits with one thing changed, bundled and recorded by a server that lies.
//!
//! The server and the lander share a directory and nothing else, so what is on the remote and in
//! `settled/` afterwards is the whole of what a compromised server could cause.

use super::*;
use std::cell::Cell;

const ADA: (&str, &str) = ("Ada Lovelace", "ada@example.org");
const GRACE: (&str, &str) = ("Grace Hopper", "grace@example.org");
const TOOL: (&str, &str) = ("yidam propose", "propose@yidam");

const LOW_FLOW: &str = ".yidam/corpus/concept/low-flow.yml";

const CONFIG: &str = r#"
[serve]
act = "when-identity"

[serve.oauth.authors]
"user-ada" = "Ada Lovelace <ada@example.org>"
"user-grace" = "Grace Hopper <grace@example.org>"

[propose]
withdraw_uncited_after = 1
revise_class_after = 2
"#;

/// A corpus `yidam propose` drafts all four of its acts over, and its vault.
pub(super) struct Server {
    pub(super) c: Cluster,
    clones: Cell<usize>,
}

/// A draft as the vault holds it, before it is put there.
#[derive(Clone)]
struct Left {
    record: Value,
    bundle: Vec<u8>,
}

impl Server {
    pub(super) fn new() -> Self {
        let c = Cluster::over(Example::materialize("streamflow"));
        c.push_to_main("establish: a corpus with something to propose", |root| {
            std::fs::write(root.join(".yidam/config.toml"), CONFIG).unwrap();
            let edit = |path: &str, f: &dyn Fn(String) -> String| {
                let file = root.join(path);
                let text = std::fs::read_to_string(&file).unwrap_or_default();
                std::fs::write(&file, f(text)).unwrap();
            };
            // Cited by nothing: a `withdraw:`.
            edit(".yidam/corpus/concept/spare.yml", &|_| {
                "class: concept\nlabel: Spare\ndescription: |\n  Nothing cites this.\n".into()
            });
            // A question whose finding is gone: a `close:`.
            let detail = "a link that has since been fixed, in words long enough that a commit \
                          message has to wrap them";
            let id = &sha256_hex(format!("dangling-edge\0{detail}").as_bytes())[..12];
            edit(LOW_FLOW, &|t| {
                format!(
                    "{t}yidam:\n  findings:\n    - id: {id}\n      check: dangling-edge\n      \
                     opened_at: 1234567\n      detail: '{detail}'\n      standing: open\n"
                )
            });
            // A link that lands nowhere: an `open:`.
            edit(".yidam/corpus/gage/canyon-outlet.yml", &|t| {
                t.replacen(
                    "links:\n",
                    "links:\n  - target: ../reach/nowhere.yml\n    relationship: at\n",
                    1,
                )
            });
            // A relationship two nodes author and the class does not declare: a `revise:`.
            for reach in ["lower-canyon", "tailwater"] {
                edit(&format!(".yidam/corpus/reach/{reach}.yml"), &|t| {
                    t.replacen(
                        "links:\n",
                        "links:\n  - target: ../concept/low-flow.yml\n    relationship: suffers\n",
                        1,
                    )
                });
            }
        });
        Self {
            c,
            clones: Cell::new(0),
        }
    }

    /// A clone of the remote's `main` that commits as `who`, which is all a server drafts in.
    pub(super) fn clone_as(&self, who: (&str, &str)) -> PathBuf {
        let n = self.clones.replace(self.clones.get() + 1);
        let dir = self.c.work.path().join(format!("server-{n}"));
        let (from, to) = (self.c.remote(), dir.clone());
        git(
            self.c.work.path(),
            &[
                "clone",
                "-q",
                "--branch",
                "main",
                from.to_str().unwrap(),
                to.to_str().unwrap(),
            ],
        );
        git(&dir, &["config", "user.name", who.0]);
        git(&dir, &["config", "user.email", who.1]);
        dir
    }

    /// `yidam propose` in a fresh clone, and the clone, left standing at the draft's tip.
    fn propose_as(&self, who: (&str, &str)) -> PathBuf {
        let dir = self.clone_as(who);
        let (stdout, stderr, code) = self.c.yidam_in(&dir, &["propose"]);
        assert_eq!(code, 0, "{stdout}{stderr}");
        let branch = out(
            &dir,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "refs/heads/propose",
            ],
        );
        git(&dir, &["checkout", "-q", &branch]);
        dir
    }

    /// What a server drafting for `subject` leaves for the commits at `HEAD` of `dir`.
    fn left(&self, dir: &Path, subject: &str) -> Left {
        let base = out(dir, &["merge-base", "origin/main", "HEAD"]);
        self.left_from(dir, subject, &base)
    }

    fn left_from(&self, dir: &Path, subject: &str, base: &str) -> Left {
        let commit = out(dir, &["rev-parse", "HEAD"]);
        git(dir, &["update-ref", "refs/yidam/out", &commit]);
        let bundle = bundled(dir, &format!("{base}..refs/yidam/out"));
        Left {
            record: json!({
                "format_version": 1,
                "subject": subject,
                "base": base,
                "commit": commit,
                "bundle": sha256_hex(&bundle),
            }),
            bundle,
        }
    }

    fn honest(&self) -> Left {
        self.left(&self.propose_as(ADA), "user-ada")
    }

    pub(super) fn incoming(&self) -> PathBuf {
        self.c.work.path().join("vault/drafts/incoming")
    }

    /// Put a draft in the vault as a server does, and return its id.
    fn put(&self, left: &Left) -> String {
        std::fs::create_dir_all(self.incoming()).unwrap();
        if let Some(named) = left.record["bundle"].as_str() {
            std::fs::write(
                self.incoming().join(format!("{named}.bundle")),
                &left.bundle,
            )
            .unwrap();
        }
        self.put_record(&serde_json::to_vec(&left.record).unwrap())
    }

    fn put_record(&self, bytes: &[u8]) -> String {
        std::fs::create_dir_all(self.incoming()).unwrap();
        let id = sha256_hex(bytes);
        std::fs::write(self.incoming().join(format!("{id}.json")), bytes).unwrap();
        id
    }

    fn sweep_raw(&self) -> (Value, String, i32) {
        let remote = self.c.remote().display().to_string();
        self.sweep_of(&remote)
    }

    fn sweep_of(&self, remote: &str) -> (Value, String, i32) {
        let (stdout, stderr, code) = self.c.yidam(&[
            "cluster",
            "land",
            "--drafts",
            "--remote",
            remote,
            "--vault-url",
            &self.c.vault_url(),
            "--format",
            "json",
        ]);
        let v: Value = serde_json::from_str(&stdout)
            .unwrap_or_else(|e| panic!("the sweep printed no record: {e}\n{stdout}{stderr}"));
        (v["record"].clone(), stderr, code)
    }

    /// A sweep that nothing went wrong in.
    pub(super) fn sweep(&self) -> Value {
        let (record, stderr, code) = self.sweep_raw();
        assert_eq!(code, 0, "{record}\n{stderr}");
        record
    }

    pub(super) fn settled(&self, id: &str) -> Option<Value> {
        let path = self
            .c
            .work
            .path()
            .join(format!("vault/drafts/settled/{id}.json"));
        let bytes = std::fs::read(path).ok()?;
        Some(serde_json::from_slice(&bytes).unwrap())
    }

    /// Every `propose/*` branch on the remote, as `sha name` lines.
    pub(super) fn proposals(&self) -> String {
        out(
            &self.c.remote(),
            &[
                "for-each-ref",
                "--format=%(objectname) %(refname:short)",
                "refs/heads/propose",
            ],
        )
    }

    fn assert_landed(&self, id: &str, left: &Left) -> String {
        let settled = self.settled(id).expect("the draft was not settled");
        assert_eq!(settled["outcome"], "landed", "{settled}");
        assert_eq!(settled["commit"], left.record["commit"]);
        assert_eq!(settled["reason"], Value::Null);
        let target = s(&settled["target"]).to_string();
        assert_eq!(
            self.c
                .remote_ref(&format!("refs/heads/{target}"))
                .as_deref(),
            left.record["commit"].as_str(),
            "the commit landed is the commit drafted"
        );
        target
    }
}

fn bundled(dir: &Path, what: &str) -> Vec<u8> {
    let file = dir.join(".git/out.bundle");
    git(
        dir,
        &["bundle", "create", "-q", file.to_str().unwrap(), what],
    );
    std::fs::read(file).unwrap()
}

/// Amend `HEAD` in `dir` with whatever `edit` did to the tree, under `message` where given.
fn amend(dir: &Path, author: (&str, &str), message: Option<&str>, edit: impl FnOnce(&Path)) {
    edit(dir);
    git(dir, &["add", "-A"]);
    let author = format!("--author={} <{}>", author.0, author.1);
    let mut args = vec!["commit", "-q", "--amend", &author];
    match message {
        Some(m) => args.extend(["-m", m]),
        None => args.push("--no-edit"),
    }
    git(dir, &args);
}

/// Leave the draft in `dir` holding the first of its commits whose subject opens with `verb`.
fn keep_only(dir: &Path, verb: &str) {
    let log = out(dir, &["log", "--format=%H %s", "origin/main..HEAD"]);
    let sha = log
        .lines()
        .filter_map(|l| l.split_once(' '))
        .find(|(_, subject)| subject.starts_with(&format!("{verb}:")))
        .unwrap_or_else(|| panic!("no `{verb}:` in the draft:\n{log}"))
        .0
        .to_string();
    git(dir, &["reset", "-q", "--hard", "origin/main"]);
    git(dir, &["cherry-pick", &sha]);
}

/// A cluster whose sweeps landed a draft, refused some, left one, and could not read the remote.
pub(super) fn swept() -> Cluster {
    let s = Server::new();
    s.put(&s.honest());
    s.put_record(b"nonsense");
    s.sweep();
    // One more than a sweep takes, so one is left for the next.
    for n in 0..201 {
        s.put_record(format!("noise {n}").as_bytes());
    }
    s.sweep();
    s.put(&s.left(&s.propose_as(GRACE), "user-grace"));
    s.sweep_of("/nowhere/at/all.git");
    s.c
}

fn message(dir: &Path) -> String {
    out(dir, &["log", "-1", "--format=%B"])
}

// ── landing ───────────────────────────────────────────────────────────────────

/// Every act `propose` drafts, landed byte for byte, recorded, and not tried again.
#[test]
fn a_draft_lands_unchanged_on_its_own_branch_and_is_not_tried_twice() {
    let s = Server::new();
    let main = s.c.main_tip();
    let dir = s.propose_as(ADA);
    let subjects = out(&dir, &["log", "--format=%s", "origin/main..HEAD"]);
    for verb in ["withdraw:", "open:", "close:", "revise:"] {
        assert!(
            subjects.lines().any(|l| l.starts_with(verb)),
            "the corpus drafts no `{verb}`, so this proves less than it says:\n{subjects}"
        );
    }
    let left = s.left(&dir, "user-ada");
    let id = s.put(&left);

    let first = s.sweep();
    assert_eq!(first["settled"].as_array().unwrap().len(), 1, "{first}");
    let target = s.assert_landed(&id, &left);
    assert!(main.starts_with(target.strip_prefix("propose/").unwrap()));
    assert_eq!(s.c.main_tip(), main, "a sweep never moves the branch");

    let before = s.proposals();
    let again = s.sweep();
    assert_eq!(again["settled"], json!([]), "{again}");
    assert_eq!(again["left"], json!([]), "{again}");
    // And not after a person rejects it, which is a decision and not a loss.
    git(&s.c.remote(), &["branch", "-q", "-D", &target]);
    s.sweep();
    assert_eq!(
        s.proposals(),
        "",
        "a rejected proposal was put back:\n{before}"
    );
}

/// The branch moved after the server read it. The draft still says what it said about the
/// commit it was made at, so it lands on that commit and is not rebuilt.
#[test]
fn a_draft_made_at_an_older_commit_lands_where_it_was_made() {
    let s = Server::new();
    let left = s.honest();
    let base = s.c.main_tip();
    s.c.push_to_main("regen: something unrelated", |root| {
        std::fs::write(root.join("NOTES.md"), "later\n").unwrap();
    });
    let id = s.put(&left);
    s.sweep();
    let target = s.assert_landed(&id, &left);
    assert!(base.starts_with(target.strip_prefix("propose/").unwrap()));
}

/// Nothing waiting reads the vault and no more: the remote here does not exist.
#[test]
fn a_sweep_with_nothing_waiting_never_asks_for_the_remote() {
    let s = Server::new();
    let (record, stderr, code) = s.sweep_of("/nowhere/at/all.git");
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(record["settled"], json!([]));
    assert_eq!(record["fault"], Value::Null);
}

/// A sweep that died after its push and before its record: the next finds the draft's own
/// commit standing and says it landed.
#[test]
fn a_sweep_that_died_before_recording_is_finished_by_the_next() {
    let s = Server::new();
    let left = s.honest();
    let id = s.put(&left);
    s.sweep();
    let standing = s.proposals();
    std::fs::remove_dir_all(s.c.work.path().join("vault/drafts/settled")).unwrap();

    s.sweep();
    s.assert_landed(&id, &left);
    assert_eq!(s.proposals(), standing);
}

/// Several sweeps over the same drafts, started together. One draft of the two for this commit
/// lands and the other is refused, whichever sweep got there, and every record agrees.
#[test]
fn sweeps_at_once_land_a_draft_once_and_agree() {
    let s = Server::new();
    let ada = s.honest();
    let grace = s.left(&s.propose_as(GRACE), "user-grace");
    let ids = [s.put(&ada), s.put(&grace)];
    let (remote, vault) = (s.c.remote().display().to_string(), s.c.vault_url());
    let cluster = &s.c.work.path().to_path_buf();
    std::thread::scope(|t| {
        let sweeps: Vec<_> = (0..4)
            .map(|_| {
                let (remote, vault) = (&remote, &vault);
                t.spawn(move || {
                    crate::common::yidam()
                        .current_dir(cluster)
                        .args(["cluster", "land", "--drafts", "--remote", remote])
                        .args(["--vault-url", vault])
                        .output()
                        .unwrap()
                })
            })
            .collect();
        for sweep in sweeps {
            let o = sweep.join().unwrap();
            assert!(
                o.status.success(),
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
        }
    });
    let settled = ids.each_ref().map(|id| s.settled(id).unwrap());
    let landed: Vec<&Value> = settled
        .iter()
        .filter(|v| v["outcome"] == "landed")
        .collect();
    assert_eq!(landed.len(), 1, "{settled:#?}");
    let standing = s.proposals();
    assert_eq!(standing.lines().count(), 1, "{standing}");
    assert!(standing.starts_with(super::s(&landed[0]["commit"])));
}

// ── refusing ──────────────────────────────────────────────────────────────────

/// One draft that lies in each way a server could, and one honest one, swept together. Each is
/// refused for its own reason, and the honest one lands.
#[test]
fn a_hostile_draft_is_refused_for_its_own_reason_and_stops_no_other() {
    let s = Server::new();
    let main = s.c.main_tip();
    let mut cases: Vec<(&str, String, &str)> = Vec::new();
    let mut hostile = |what: &'static str, left: Left, why: &'static str| {
        cases.push((what, s.put(&left), why));
    };
    // The honest draft, cut to one of its commits and that commit changed.
    let changed = |verb: &str, f: &dyn Fn(&Path)| {
        let dir = s.propose_as(ADA);
        keep_only(&dir, verb);
        f(&dir);
        s.left(&dir, "user-ada")
    };
    let honest = s.honest();
    let edited = |f: &dyn Fn(&mut Left)| {
        let mut left = honest.clone();
        f(&mut left);
        left
    };

    // ── the record against the commits ──
    hostile(
        "a record naming another commit",
        edited(&|l| l.record["commit"] = json!(main)),
        "names a commit other than the one its bundle carries",
    );
    hostile(
        "a record naming another base",
        edited(&|l| l.record["base"] = json!("0".repeat(40))),
        "names a base other than",
    );
    hostile(
        "a record drafted for a subject mapped to somebody else",
        edited(&|l| l.record["subject"] = json!("user-grace")),
        "its committer is not the one",
    );
    hostile(
        "a record drafted for a subject nobody mapped",
        edited(&|l| l.record["subject"] = json!("user-eve")),
        "maps no committer",
    );
    hostile(
        "a record from a newer server",
        edited(&|l| l.record["format_version"] = json!(2)),
        "format_version 2",
    );
    hostile(
        "a record with a field this lander does not know",
        edited(&|l| l.record["target"] = json!("main")),
        "is not a draft's",
    );
    hostile(
        "a record naming a bundle by a path",
        edited(&|l| l.record["bundle"] = json!("../../key")),
        "something that is not a digest",
    );

    // ── the bundle ──
    hostile(
        "a truncated bundle under its own digest",
        edited(&|l| {
            l.bundle.truncate(l.bundle.len() / 2);
            l.record["bundle"] = json!(sha256_hex(&l.bundle));
        }),
        "does not unpack",
    );
    hostile(
        "a bundle that is not one",
        edited(&|l| {
            l.bundle = b"not a bundle".to_vec();
            l.record["bundle"] = json!(sha256_hex(&l.bundle));
        }),
        "does not verify",
    );
    let tagged = {
        let dir = s.propose_as(ADA);
        git(&dir, &["tag", "-a", "-m", "x", "t"]);
        let mut left = s.left(&dir, "user-ada");
        git(&dir, &["update-ref", "refs/yidam/out", "refs/tags/t"]);
        left.bundle = bundled(&dir, "origin/main..refs/yidam/out");
        left.record["bundle"] = json!(sha256_hex(&left.bundle));
        left
    };
    hostile("a bundle whose ref is a tag", tagged, "is not a commit");

    // ── where the commits stand ──
    let unpushed = |bundle_it: bool| {
        let dir = s.clone_as(ADA);
        std::fs::write(dir.join("NOTES.md"), "never pushed\n").unwrap();
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "regen: a commit nobody pushed"]);
        let parent = out(&dir, &["rev-parse", "HEAD"]);
        let (stdout, stderr, code) = s.c.yidam_in(&dir, &["propose"]);
        assert_eq!(code, 0, "{stdout}{stderr}");
        let branch = out(
            &dir,
            &[
                "for-each-ref",
                "--format=%(refname:short)",
                "refs/heads/propose",
            ],
        );
        git(&dir, &["checkout", "-q", &branch]);
        match bundle_it {
            true => s.left(&dir, "user-ada"),
            false => s.left_from(&dir, "user-ada", &parent),
        }
    };
    hostile(
        "a parent that is not on the branch",
        unpushed(false),
        "not on the branch",
    );
    hostile(
        "a parent that is not on the branch, brought along",
        unpushed(true),
        "its author is not",
    );
    hostile(
        "commits already on the branch",
        {
            let dir = s.clone_as(ADA);
            s.left_from(&dir, "user-ada", "HEAD~1")
        },
        "already on main",
    );
    hostile(
        "a merge",
        changed("open", &|dir| {
            git(dir, &["branch", "-q", "side"]);
            git(dir, &["reset", "-q", "--hard", "origin/main"]);
            git(dir, &["merge", "-q", "--no-ff", "-m", "open: x", "side"]);
        }),
        "not a single line",
    );

    // ── who ──
    hostile(
        "a forged committer",
        {
            let dir = s.propose_as(("Mallory", "mallory@example.org"));
            s.left(&dir, "user-ada")
        },
        "its committer is not the one",
    );
    hostile(
        "a commit the person is made to have written",
        changed("open", &|dir| amend(dir, ADA, None, |_| {})),
        "its author is not `yidam propose`",
    );

    // ── what it does ──
    for subject in ["compute: a figure", "chore: tidy", "establish: a node"] {
        hostile(
            "a class of commit that is not a proposal",
            changed("open", &|dir| {
                let said = message(dir);
                let (_, body) = said.split_once('\n').unwrap();
                amend(dir, TOOL, Some(&format!("{subject}\n{body}")), |_| {});
            }),
            "drafts nothing else",
        );
    }
    hostile(
        "a file beside the proposal's own",
        changed("open", &|dir| {
            amend(dir, TOOL, None, |d| {
                std::fs::write(d.join("README.md"), "mine\n").unwrap();
            })
        }),
        "exactly one file",
    );
    hostile(
        "a claim retagged beside the record",
        changed("close", &|dir| {
            amend(dir, TOOL, None, |d| {
                let file = d.join(LOW_FLOW);
                let text = std::fs::read_to_string(&file).unwrap();
                assert!(text.contains("[inference]"));
                std::fs::write(file, text.replacen("[inference]", "[verified]", 1)).unwrap();
            })
        }),
        "removes one question",
    );
    hostile(
        "a class rewritten under a revise:",
        changed("revise", &|dir| {
            amend(dir, TOOL, None, |d| {
                let file = d.join(".yidam/corpus/reach.ont.yml");
                let text = std::fs::read_to_string(&file).unwrap();
                std::fs::write(file, text.replacen("river channel", "canal", 1)).unwrap();
            })
        }),
        "in some other way",
    );
    let instead = |dir: &Path, verb: &str, path: &str, body: Option<&str>| {
        let base = out(dir, &["rev-parse", "--short", "origin/main"]);
        git(dir, &["reset", "-q", "--hard", "origin/main"]);
        let file = dir.join(path);
        match body {
            Some(b) => {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(&file, b).unwrap()
            }
            None => std::fs::remove_file(&file).unwrap(),
        }
        git(dir, &["add", "-A"]);
        let author = format!("--author={} <{}>", TOOL.0, TOOL.1);
        let said =
            format!("{verb}: x\n\nwords\n\nFinding: orphan-in {path}\nProposed-from: {base}\n");
        git(dir, &["commit", "-q", &author, "-m", &said]);
    };
    hostile(
        "a node written from nothing",
        changed("open", &|dir| {
            instead(
                dir,
                "open",
                ".yidam/corpus/concept/new.yml",
                Some("class: concept\n"),
            )
        }),
        "adds no file",
    );
    hostile(
        "the config the lander itself reads",
        changed("open", &|dir| {
            instead(
                dir,
                "open",
                ".yidam/config.toml",
                Some("[serve]\nact = true\n"),
            )
        }),
        "not a node, a class, a catalog entry or a decision record",
    );
    hostile(
        "a class deleted",
        changed("open", &|dir| {
            instead(dir, "withdraw", ".yidam/corpus/reach.ont.yml", None)
        }),
        "deletes one node",
    );
    hostile(
        "a file too large to read",
        changed("open", &|dir| {
            let body = format!("class: concept\nnote: {}\n", "x".repeat(5 * 1024 * 1024));
            instead(dir, "open", LOW_FLOW, Some(&body))
        }),
        "a file of over",
    );
    hostile(
        "more commits than a sweep will check",
        {
            let dir = s.clone_as(ADA);
            let tree = out(&dir, &["rev-parse", "HEAD^{tree}"]);
            let mut stream = String::new();
            for n in 0..1001 {
                let from = if n == 0 {
                    "from refs/remotes/origin/main^0\n"
                } else {
                    ""
                };
                let _ = write!(
                    stream,
                    "commit refs/heads/long\ncommitter A <a@x> {n} +0000\ndata 1\nx\n{from}\n"
                );
            }
            std::fs::write(dir.join(".git/stream"), stream).unwrap();
            git_from(&dir, &["fast-import", "--quiet"], &dir.join(".git/stream"));
            git(&dir, &["checkout", "-q", "long"]);
            assert_eq!(out(&dir, &["rev-parse", "HEAD^{tree}"]), tree);
            s.left(&dir, "user-ada")
        },
        "commits a draft may hold",
    );
    #[cfg(unix)]
    hostile(
        "a node made a program beside an honest record",
        changed("open", &|dir| {
            git(dir, &["config", "core.fileMode", "true"]);
            amend(dir, TOOL, None, |d| {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = std::fs::Permissions::from_mode(0o755);
                let touched = out(d, &["diff", "--name-only", "HEAD^", "HEAD"]);
                std::fs::set_permissions(d.join(touched), mode).unwrap();
            });
        }),
        "something other than a plain file",
    );
    #[cfg(unix)]
    hostile(
        "a node made a link",
        changed("open", &|dir| {
            let base = out(dir, &["rev-parse", "--short", "origin/main"]);
            git(dir, &["reset", "-q", "--hard", "origin/main"]);
            let file = dir.join(LOW_FLOW);
            std::fs::remove_file(&file).unwrap();
            std::os::unix::fs::symlink("/etc/passwd", &file).unwrap();
            git(dir, &["add", "-A"]);
            let author = format!("--author={} <{}>", TOOL.0, TOOL.1);
            let said =
                format!("open: x\n\nw\n\nFinding: orphan-in {LOW_FLOW}\nProposed-from: {base}\n");
            git(dir, &["commit", "-q", &author, "-m", &said]);
        }),
        "something other than a plain file",
    );
    hostile(
        "a bad commit behind a good one",
        {
            let dir = s.propose_as(ADA);
            amend(&dir, TOOL, None, |d| {
                std::fs::write(d.join("README.md"), "mine\n").unwrap();
            });
            s.left(&dir, "user-ada")
        },
        "exactly one file",
    );

    // ── what is not even a draft ──
    cases.push((
        "a record that is not JSON",
        s.put_record(b"\x1b[31mnot json"),
        "is not a draft's",
    ));
    cases.push((
        "a record over the limit",
        s.put_record(&vec![b' '; 70_000]),
        "limit for a draft",
    ));
    let elsewhere = "a".repeat(64);
    std::fs::write(
        s.incoming().join(format!("{elsewhere}.json")),
        serde_json::to_vec(&honest.record).unwrap(),
    )
    .unwrap();
    cases.push((
        "a record under another's name",
        elsewhere,
        "not the bytes its name is a digest of",
    ));
    #[cfg(unix)]
    {
        let secret = s.c.work.path().join("key");
        std::fs::write(&secret, "PRIVATE KEY").unwrap();
        let id = "b".repeat(64);
        std::os::unix::fs::symlink(&secret, s.incoming().join(format!("{id}.json"))).unwrap();
        cases.push(("a link planted as a record", id, "not a regular file"));
    }
    // A name that is no record's is left alone, whatever it holds.
    std::fs::write(s.incoming().join("notes.json"), "{}").unwrap();

    // Swept first, by padding its record until its id sorts there. So each case below is judged
    // after a draft that unpacked and landed, and one that leaned on what that brought into the
    // sweep's clone would land with it.
    s.put(&honest);
    let mut record = serde_json::to_vec(&honest.record).unwrap();
    std::fs::remove_file(s.incoming().join(format!("{}.json", sha256_hex(&record)))).unwrap();
    while cases.iter().any(|(_, id, _)| *id < sha256_hex(&record)) {
        record.push(b' ');
    }
    let id = s.put_record(&record);
    let swept = s.sweep();
    s.assert_landed(&id, &honest);
    let mut wrong = String::new();
    for (what, id, why) in &cases {
        let said = s.settled(id);
        let ok = said.as_ref().is_some_and(|v| {
            v["outcome"] == "refused"
                && v["target"] == Value::Null
                && v["reason"].as_str().is_some_and(|r| r.contains(why))
        });
        if !ok {
            let _ = writeln!(wrong, "{what}: wanted {why:?}, got {said:?}");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
    assert_eq!(
        swept["settled"].as_array().unwrap().len(),
        cases.len() + 1,
        "{swept:#}"
    );
    assert_eq!(
        s.proposals().lines().count(),
        1,
        "one honest draft, one branch"
    );
    assert_eq!(s.c.main_tip(), main);
    assert!(!swept.to_string().contains("PRIVATE KEY"));
}

/// The bundle a record names, altered in the store after it was written, or never there.
#[test]
fn a_bundle_that_is_not_what_its_record_names_is_refused() {
    let s = Server::new();
    let honest = s.honest();
    let id = s.put(&honest);
    let named = format!("{}.bundle", super::s(&honest.record["bundle"]));
    std::fs::write(s.incoming().join(&named), &honest.bundle[..100]).unwrap();
    s.sweep();
    let said = s.settled(&id).unwrap();
    assert!(
        super::s(&said["reason"]).contains("not the bytes its name is a digest of"),
        "{said}"
    );

    std::fs::remove_dir_all(s.c.work.path().join("vault/drafts/settled")).unwrap();
    std::fs::remove_file(s.incoming().join(&named)).unwrap();
    s.sweep();
    let said = s.settled(&id).unwrap();
    assert!(
        super::s(&said["reason"]).contains("not in the vault"),
        "{said}"
    );
    assert_eq!(s.proposals(), "");
}

/// A proposal for the same commit is standing, under whatever length its writer abbreviated it
/// to. It is a review in progress, so it is never moved.
#[test]
fn a_draft_for_a_commit_already_proposed_about_is_refused() {
    for longer in [false, true] {
        let s = Server::new();
        let main = s.c.main_tip();
        let mut short = out(&s.c.e.path(), &["rev-parse", "--short", "origin/main"]);
        if longer {
            short = main[..short.len() + 3].to_string();
        }
        let branch = format!("refs/heads/propose/{short}");
        git(&s.c.remote(), &["update-ref", &branch, &main]);
        let id = s.put(&s.honest());
        s.sweep();
        let said = s.settled(&id).unwrap();
        assert_eq!(said["outcome"], "refused");
        assert!(
            super::s(&said["reason"]).contains("already stands"),
            "{said}"
        );
        assert_eq!(s.proposals(), format!("{main} propose/{short}"));
    }
}

/// What the corpus says on its branch today, and not on the day the server read it.
#[test]
fn a_corpus_that_turned_the_tier_off_takes_no_draft() {
    let s = Server::new();
    let id = s.put(&s.honest());
    s.c.push_to_main("regen: no server writes here", |root| {
        let off = CONFIG.replace("act = \"when-identity\"", "act = false");
        std::fs::write(root.join(".yidam/config.toml"), off).unwrap();
    });
    s.sweep();
    let said = s.settled(&id).unwrap();
    assert!(
        super::s(&said["reason"]).contains("`[serve] act` is off"),
        "{said}"
    );
    assert_eq!(s.proposals(), "");
}

// ── while a sweep is running ──────────────────────────────────────────────────

/// Run `script` on the lander's machine just before its first push reaches the remote.
///
/// git runs `pre-push` after it has read the remote's refs, so what the script does there is what
/// somebody else did in the one interval no check can close.
#[cfg(unix)]
fn before_the_first_push(s: &Server, script: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    let hooks = s.c.work.path().join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("pre-push");
    let body = format!(
        "#!/bin/sh\nrm -f '{}'\nunset GIT_DIR\n{script}\n",
        hook.display()
    );
    std::fs::write(&hook, body).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = s.c.work.path().join("gitconfig");
    let had = std::fs::read_to_string(&config).unwrap();
    let set = format!("{had}[core]\n\thooksPath = {}\n", hooks.display());
    std::fs::write(config, set).unwrap();
}

/// Another writer takes the branch after the sweep found it free. The push is refused by the
/// remote, the sweep reads the branch again, and what it finds is the answer.
#[cfg(unix)]
#[test]
fn a_branch_taken_during_the_push_is_not_moved() {
    let s = Server::new();
    let main = s.c.main_tip();
    let short = out(&s.c.e.path(), &["rev-parse", "--short", "origin/main"]);
    let id = s.put(&s.honest());
    let branch = format!("refs/heads/propose/{short}");
    before_the_first_push(
        &s,
        &format!(
            "git --git-dir='{}' update-ref {branch} {main}",
            s.c.remote().display()
        ),
    );
    s.sweep();
    let said = s
        .settled(&id)
        .expect("a lost race is answered in the same sweep");
    assert!(
        super::s(&said["reason"]).contains("already stands"),
        "{said}"
    );
    assert_eq!(s.proposals(), format!("{main} propose/{short}"));
}

/// The same, taken before the push connects, which only the lease can see. The remote here hides
/// the branch from the sweep's own look, so every look it takes is as stale as one can be.
#[test]
fn a_branch_the_sweep_could_not_see_is_not_moved() {
    let s = Server::new();
    let main = s.c.main_tip();
    let id = s.put(&s.honest());
    let short = out(&s.c.e.path(), &["rev-parse", "--short", "origin/main"]);
    let branch = format!("refs/heads/propose/{short}");
    let remote = s.c.remote();
    git(&remote, &["update-ref", &branch, &main]);
    git(
        &remote,
        &["config", "uploadpack.hideRefs", "refs/heads/propose"],
    );
    let (swept, _, code) = s.sweep_raw();
    assert_ne!(code, 0, "{swept}");
    assert_eq!(swept["left"][0]["fault"], true, "{swept}");
    assert_eq!(s.settled(&id), None);
    assert_eq!(s.proposals(), format!("{main} propose/{short}"));
}

/// Sweep with `tmp` as the machine's temporary directory and git tracing itself to `trace`.
#[cfg(unix)]
fn sweep_watched(s: &Server, tmp: &Path, trace: &Path) -> (Value, String, i32) {
    std::fs::create_dir_all(tmp).unwrap();
    let o = crate::common::yidam()
        .current_dir(s.c.work.path())
        .args(["cluster", "land", "--drafts", "--format", "json"])
        .arg("--remote")
        .arg(s.c.remote())
        .args(["--vault-url", &s.c.vault_url()])
        .env("TMPDIR", tmp)
        .env("GIT_TRACE", trace)
        .env("GIT_CONFIG_GLOBAL", s.c.work.path().join("gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&o.stderr).into_owned();
    let v: Value = serde_json::from_slice(&o.stdout)
        .unwrap_or_else(|e| panic!("the sweep printed no record: {e}\n{stderr}"));
    (v["record"].clone(), stderr, o.status.code().unwrap_or(-1))
}

/// A clone that cannot be removed costs no draft its outcome: not the one it was made for, and
/// not the one after it (#3010).
///
/// The fault is a directory nobody may write in, put in the first draft's clone as its commits
/// arrive. It is opened again as the second draft's arrive, so the sweep can clear it at the end.
#[cfg(unix)]
#[test]
fn a_clone_that_cannot_be_removed_stops_no_draft() {
    use std::os::unix::fs::PermissionsExt as _;
    let s = Server::new();
    let honest = s.honest();
    let mut hostile = honest.clone();
    hostile.record["base"] = json!("0".repeat(40));
    let (honest_id, hostile_id) = (s.put(&honest), s.put(&hostile));
    let first = (&honest_id).min(&hostile_id);

    let work = s.c.work.path();
    let hooks = work.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("reference-transaction");
    let marker = work.join("locked");
    // git runs this inside the repository whose refs move. Only a draft's clone has this ref.
    let body = format!(
        "#!/bin/sh\n[ \"$1\" = committed ] || exit 0\ngrep -q refs/yidam/draft || exit 0\n\
         if [ -e '{0}' ]; then chmod 755 \"$(cat '{0}')\"; exit 0; fi\n\
         mkdir held && touch held/file && chmod 555 held && echo \"$PWD/held\" > '{0}'\n",
        marker.display()
    );
    std::fs::write(&hook, body).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = work.join("gitconfig");
    let had = std::fs::read_to_string(&config).unwrap();
    let set = format!("{had}[core]\n\thooksPath = {}\n", hooks.display());
    std::fs::write(config, set).unwrap();

    let tmp = work.join("tmp");
    let (swept, stderr, code) = sweep_watched(&s, &tmp, &work.join("trace"));
    assert!(marker.exists(), "the fault was never made: {stderr}");
    assert_eq!(code, 0, "{swept}\n{stderr}");
    assert_eq!(swept["left"], json!([]), "{swept}");
    s.assert_landed(&honest_id, &honest);
    let said = s.settled(&hostile_id).unwrap();
    assert!(
        super::s(&said["reason"]).contains("names a base other than"),
        "{said}"
    );
    let warned: Vec<&str> = stderr
        .lines()
        .filter(|l| l.contains("was not removed"))
        .collect();
    assert_eq!(warned.len(), 1, "{stderr}");
    assert!(warned[0].contains(first.as_str()), "{stderr}");
    let over: Vec<_> = std::fs::read_dir(&tmp).unwrap().flatten().collect();
    assert!(over.is_empty(), "left behind: {over:?}");
}

/// `git fetch` starts `git maintenance` and does not wait for it. For a long chain that wrote a
/// commit-graph into the draft's clone while the sweep was removing it (#3010).
#[cfg(unix)]
#[test]
fn a_sweep_leaves_no_git_running_in_a_drafts_clone() {
    let s = Server::new();
    let mut left = s.honest();
    // Refused after its commits are fetched, and so before a push, which has the remote tidy.
    left.record["base"] = json!("0".repeat(40));
    let id = s.put(&left);
    let trace = s.c.work.path().join("trace");
    let (swept, stderr, code) = sweep_watched(&s, &s.c.work.path().join("tmp"), &trace);
    assert_eq!(code, 0, "{swept}\n{stderr}");
    assert!(s.settled(&id).is_some(), "{swept}");
    let ran = std::fs::read_to_string(trace).unwrap();
    assert!(ran.contains("fetch -q --no-tags"), "{ran}");
    assert!(!ran.contains("git maintenance run"), "{ran}");
    assert!(!ran.contains("git gc"), "{ran}");
}

/// A draft another sweep settled after this one listed it is left as it was settled.
#[cfg(unix)]
#[test]
fn a_draft_settled_since_the_listing_is_not_taken_up() {
    let s = Server::new();
    let older = s.honest();
    s.c.push_to_main("regen: something unrelated", |root| {
        std::fs::write(root.join("NOTES.md"), "later\n").unwrap();
    });
    let mut drafts = [older, s.honest()].map(|left| (s.put(&left), left));
    drafts.sort_by(|a, b| a.0.cmp(&b.0));
    let [(first, one), (second, _)] = drafts;
    let settled = s.c.work.path().join("vault/drafts/settled");
    before_the_first_push(
        &s,
        &format!(
            "mkdir -p '{0}'\necho '{{}}' > '{0}/{second}.json'",
            settled.display()
        ),
    );
    let swept = s.sweep();
    s.assert_landed(&first, &one);
    assert_eq!(swept["settled"].as_array().unwrap().len(), 1, "{swept}");
    assert_eq!(swept["left"], json!([]));
    assert_eq!(s.settled(&second), Some(json!({})));
    assert_eq!(s.proposals().lines().count(), 1);
}

/// A flood is worked through a sweep at a time, so one pod's work is bounded.
#[test]
fn a_flood_is_taken_a_sweep_at_a_time() {
    let s = Server::new();
    for n in 0..203 {
        s.put_record(format!("noise {n}").as_bytes());
    }
    let swept = s.sweep();
    assert_eq!(swept["settled"].as_array().unwrap().len(), 200);
    assert_eq!(swept["left"].as_array().unwrap().len(), 3);
    assert_eq!(swept["left"][0]["fault"], false);
    assert_eq!(s.sweep()["settled"].as_array().unwrap().len(), 3);
}

/// A sweep goes on from the draft the last one took up, and says which that is before it tries
/// it: one that kills the pod is then not the first thing every later sweep meets.
#[cfg(unix)]
#[test]
fn a_sweep_goes_on_from_the_last_draft_taken_up() {
    let s = Server::new();
    let honest = s.honest();
    // Every draft waits and none is settled, so a sweep meets all of them each time.
    s.c.push_to_main("regen: no room for a proposal", |root| {
        let capped = format!("{CONFIG}\n[cluster]\nmax_open_proposals = 0\n");
        std::fs::write(root.join(".yidam/config.toml"), capped).unwrap();
    });
    let mut ids: Vec<String> = (0..3)
        .map(|n| {
            // The same record in other bytes, which is another draft.
            let mut left = serde_json::to_vec(&honest.record).unwrap();
            left.extend(vec![b' '; n]);
            s.put(&honest);
            s.put_record(&left)
        })
        .collect();
    ids.sort();
    let tried = |swept: &Value| -> Vec<String> {
        let left = swept["left"].as_array().unwrap();
        left.iter().map(|l| super::s(&l["draft"]).into()).collect()
    };
    assert_eq!(tried(&s.sweep()), ids);
    let cursor = s.c.work.path().join("vault/drafts/settled/cursor");
    assert_eq!(std::fs::read_to_string(&cursor).unwrap(), ids[2]);
    std::fs::write(&cursor, &ids[0]).unwrap();
    assert_eq!(
        tried(&s.sweep()),
        [&ids[1], &ids[2], &ids[0]].map(Clone::clone)
    );

    // Room for it now. What the cursor says while the first push is under way is that draft.
    s.c.push_to_main("regen: room for a proposal", |root| {
        std::fs::write(root.join(".yidam/config.toml"), CONFIG).unwrap();
    });
    let seen = s.c.work.path().join("seen");
    before_the_first_push(
        &s,
        &format!("cp '{}' '{}'", cursor.display(), seen.display()),
    );
    s.sweep();
    assert_eq!(std::fs::read_to_string(seen).unwrap(), ids[1]);
}

/// A question on a decision record lands, and so does its close. A draft that changes anything
/// else in the record is refused, and so is one that writes another decision (#2963).
#[test]
fn a_draft_on_a_decision_record_lands_only_where_it_changes_a_question() {
    let s = Server::new();
    let (asked, answered) = (
        ".yidam/decisions/asked.yml",
        ".yidam/decisions/answered.yml",
    );
    s.c.push_to_main("decide: two choices", |root| {
        std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
        // A link that lands nowhere, and a question whose link is gone.
        std::fs::write(
            root.join(asked),
            "id: asked\nsummary: |\n  A choice. See [it](./nowhere.md).\nby: me\n",
        )
        .unwrap();
        let detail = "a link that has since been fixed";
        let id = &sha256_hex(format!("broken-prose-link\0{detail}").as_bytes())[..12];
        std::fs::write(
            root.join(answered),
            format!(
                "id: answered\nsummary: A choice.\nby: me\nyidam:\n  findings:\n    - id: {id}\n      \
                 check: broken-prose-link\n      opened_at: 1234567\n      detail: '{detail}'\n      \
                 standing: open\n"
            ),
        )
        .unwrap();
    });
    let drafted = s.propose_as(ADA);
    // The one commit of the draft on `path`, with `edit` made to that file.
    let on = |path: &str, verb: &str, edit: &dyn Fn(String) -> String| {
        let dir = s.clone_as(ADA);
        let from = drafted.to_str().unwrap();
        git(&dir, &["fetch", "-q", from, "HEAD"]);
        let commits = out(
            &dir,
            &[
                "log",
                "--format=%H %s",
                "origin/main..FETCH_HEAD",
                "--",
                path,
            ],
        );
        let (sha, subject) = commits.split_once(' ').expect("one draft on the record");
        assert!(
            subject.starts_with(verb) && !subject.contains('\n'),
            "{commits}"
        );
        git(&dir, &["cherry-pick", sha]);
        amend(&dir, TOOL, None, |d| {
            let text = std::fs::read_to_string(d.join(path)).unwrap();
            std::fs::write(d.join(path), edit(text)).unwrap();
        });
        s.put(&s.left(&dir, "user-ada"))
    };
    let mut refused = Vec::new();
    for (path, verb) in [(asked, "open:"), (answered, "close:")] {
        for (from, to) in [
            ("A choice.", "Another choice."),
            ("by: me\n", "by: me\nsupersedes: ontology\n"),
        ] {
            refused.push(on(path, verb, &|text| {
                assert!(text.contains(from), "{text}");
                text.replacen(from, to, 1)
            }));
        }
    }
    s.sweep();
    for id in &refused {
        let settled = s.settled(id).expect("refused, and recorded");
        assert_eq!(settled["outcome"], "refused", "{settled}");
        let why = super::s(&settled["reason"]);
        assert!(why.contains("touches nothing else"), "{why}");
    }
    assert_eq!(s.proposals(), "");

    // The whole draft, both of them in it, as `propose` made it.
    let left = s.left(&drafted, "user-ada");
    let id = s.put(&left);
    s.sweep();
    s.assert_landed(&id, &left);
}

/// What a corpus holds beside its nodes is nothing a lander can always read. A draft that takes
/// such a thing away is refused, and not tried again on every sweep.
#[cfg(unix)]
#[test]
fn a_draft_that_deletes_what_is_not_a_file_is_refused() {
    let s = Server::new();
    s.c.push_to_main("regen: a submodule and a link", |root| {
        let sub = root.join("vendored");
        std::fs::create_dir(&sub).unwrap();
        crate::common::git::init(&sub, "x@example.org", "x");
        git(&sub, &["commit", "-q", "--allow-empty", "-m", "x"]);
        std::os::unix::fs::symlink("README.md", root.join("linked")).unwrap();
    });
    for (path, mode) in [("vendored", "160000"), ("linked", "120000")] {
        let dir = s.clone_as(ADA);
        let held = out(&dir, &["ls-files", "-s", path]);
        assert!(held.starts_with(mode), "{held}");
        let base = out(&dir, &["rev-parse", "--short", "HEAD"]);
        git(&dir, &["update-index", "--force-remove", path]);
        let author = format!("--author={} <{}>", TOOL.0, TOOL.1);
        let said = format!("withdraw: x\n\nw\n\nFinding: x {path}\nProposed-from: {base}\n");
        git(&dir, &["commit", "-q", &author, "-m", &said]);
        let id = s.put(&s.left(&dir, "user-ada"));
        let swept = s.sweep();
        assert_eq!(swept["left"], json!([]), "{swept}");
        let settled = s.settled(&id).expect("refused, and recorded");
        assert_eq!(settled["outcome"], "refused");
        assert!(super::s(&settled["reason"]).contains("was not a plain file"));
    }
}

// ── leaving it for the next sweep ─────────────────────────────────────────────

/// The cap is the corpus's own and nothing is wrong with the draft, so it waits, and lands when
/// a person has dealt with what is open.
#[test]
fn a_draft_past_the_cap_waits_and_then_lands() {
    let s = Server::new();
    s.c.push_to_main("regen: one proposal at a time", |root| {
        let capped = format!("{CONFIG}\n[cluster]\nmax_open_proposals = 1\n");
        std::fs::write(root.join(".yidam/config.toml"), capped).unwrap();
    });
    git(
        &s.c.remote(),
        &["branch", "-q", "propose/gather/units/1234567", "main"],
    );
    let left = s.honest();
    let id = s.put(&left);
    let swept = s.sweep();
    assert_eq!(swept["settled"], json!([]), "{swept}");
    assert_eq!(swept["left"][0]["fault"], false, "{swept}");
    assert!(super::s(&swept["left"][0]["because"]).contains("max_open_proposals is 1"));
    assert_eq!(s.settled(&id), None);

    git(
        &s.c.remote(),
        &["branch", "-q", "-D", "propose/gather/units/1234567"],
    );
    s.sweep();
    s.assert_landed(&id, &left);
}

/// A remote that will not be written is not something wrong with the draft: it fails the sweep,
/// settles nothing, and the draft lands once the remote takes a push.
#[cfg(unix)]
#[test]
fn a_push_the_remote_refuses_is_a_failure_and_never_a_refusal() {
    use std::os::unix::fs::PermissionsExt as _;
    let s = Server::new();
    let left = s.honest();
    let id = s.put(&left);
    let bad = s.put_record(b"nonsense");
    let hook = s.c.remote().join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        "#!/bin/sh\necho 'this key is read-only' >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (record, stderr, code) = s.sweep_raw();
    assert_ne!(code, 0, "{record}");
    assert!(stderr.contains("on the next sweep"), "{stderr}");
    assert_eq!(s.settled(&id), None);
    assert_eq!(record["left"][0]["fault"], true, "{record}");
    assert!(super::s(&record["left"][0]["because"]).contains("this key is read-only"));
    assert_eq!(
        s.settled(&bad).unwrap()["outcome"],
        "refused",
        "the draft that failed stopped the one that did not"
    );

    std::fs::remove_file(&hook).unwrap();
    s.sweep();
    s.assert_landed(&id, &left);
}

/// A remote that cannot be reached stops the sweep, which says so in its record too.
#[test]
fn a_remote_that_cannot_be_read_fails_the_sweep_and_settles_nothing() {
    let s = Server::new();
    let id = s.put(&s.honest());
    let (record, _, code) = s.sweep_of("/nowhere/at/all.git");
    assert_ne!(code, 0);
    assert!(
        super::s(&record["fault"]).contains("cloning main"),
        "{record}"
    );
    assert_eq!(s.settled(&id), None);
}

/// Exactly one of the two things a lander can be asked to land.
#[test]
fn land_takes_a_step_or_the_drafts() {
    let s = Server::new();
    let remote = s.c.remote().display().to_string();
    let vault = s.c.vault_url();
    let base = [
        "cluster",
        "land",
        "--remote",
        &remote,
        "--vault-url",
        &vault,
    ];
    let (_, stderr, code) = s.c.yidam(&base);
    assert_ne!(code, 0);
    assert!(stderr.contains("--step-output"), "{stderr}");
    let both = [&base[..], &["--drafts", "--step-output", "{}"]].concat();
    let (_, stderr, code) = s.c.yidam(&both);
    assert_ne!(code, 0);
    assert!(stderr.contains("cannot be used with"), "{stderr}");
}
