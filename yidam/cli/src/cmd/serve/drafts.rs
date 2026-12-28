//! `propose` on a server that another machine reaches (RFC-0029 §2.2, #429).
//!
//! `yidam serve --mcp --http --oauth <file> --drafts --vault-url <url>`. The server holds no key
//! that moves a ref, on the remote or here. It builds the commits `propose` would, in scratch,
//! committed as the person the caller's verified subject maps to, and leaves them in the vault.
//! `yidam cluster land --drafts` lands them or says why not ([`crate::cmd::cluster::draft`]).
//!
//! # What the answer may say
//!
//! That the proposal is drafted. No branch exists until the lander has made one, so `written`
//! is null, as on every call that wrote no branch, and `draft` says what there is instead: an
//! id, and `waiting`. The same field on a later call says `landed` with the branch, or
//! `refused` with the reason. Two calls ask: `propose` again, or `propose` with that id.
//!
//! # One draft per person per commit
//!
//! A second call at one commit answers with the first one's draft. The commits would differ in
//! their dates alone, and the landing is create-only, so a second draft could only be refused.
//! What was drafted is remembered in memory: a restarted server drafts again, and the lander
//! refuses the copy.
//!
//! # `doubt` stays local
//!
//! A reader's words are not something the lander can check against the corpus, and it refuses
//! them (RFC-0088). So this server does not serve the tool that takes them.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use anyhow::{Context, Result};
use serde_json::{json, Value};

use super::refusal::{Code, Refusal};
use super::{Caller, ServerState};
use crate::cmd::cluster::{draft, VaultArgs};
use crate::cmd::propose::{self, write, Planned};
use crate::cmd::run::exec::Scratch;
use crate::config::Committer;
use crate::git::Git;

/// The one tool of the `act` tier this server does not serve.
pub(super) const LOCAL_ONLY: &str = "doubt";

/// What a server that drafts holds beside the corpus. Decided once, at startup.
#[derive(Debug)]
pub(crate) struct Drafting {
    /// Opened for each call and not held: a web identity's credentials expire.
    vault: VaultArgs,
    /// `[serve.oauth.authors]`.
    authors: BTreeMap<String, Committer>,
    /// The draft each subject has at each commit.
    ///
    /// Behind a lock because every snapshot of the corpus shares this one value (#2715). It
    /// is held to look a draft up or note one, and never while the vault is asked: a server
    /// answers one `propose` at a time, which is what keeps a person to one draft per commit.
    left: Mutex<BTreeMap<(String, String), String>>,
}

impl Drafting {
    #[cfg_attr(not(feature = "serve-http"), allow(dead_code))]
    pub(super) fn new(vault: VaultArgs, authors: BTreeMap<String, Committer>) -> Self {
        Self {
            vault,
            authors,
            left: Mutex::default(),
        }
    }

    /// What an operator is told at startup.
    #[cfg_attr(not(feature = "serve-http"), allow(dead_code))]
    pub(super) fn banner(&self) -> String {
        let n = self.authors.len();
        format!(
            "drafts: `propose` leaves each proposal in {} for `yidam cluster land --drafts`, as \
             one of {n} mapped {}",
            self.vault.vault_url,
            if n == 1 { "person" } else { "people" }
        )
    }

    fn left(&self) -> std::sync::MutexGuard<'_, BTreeMap<(String, String), String>> {
        self.left.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The subject calling and the person it commits as, or why it may not draft.
    ///
    /// The refusal does not repeat the subject: it is the caller's own, and goes to whoever
    /// reads the transcript.
    fn author(&self, caller: &Caller) -> Result<(String, Committer), Refusal> {
        let Caller::Subject(subject) = caller else {
            return Err(refused(
                "this server drafts for a caller it can name, and this call carries no \
                 verified subject",
            ));
        };
        match self.authors.get(subject) {
            Some(author) => Ok((subject.clone(), author.clone())),
            None => Err(refused(
                "`[serve.oauth.authors]` in this corpus maps your token's subject to nobody, \
                 so there is no one to commit as. Whoever keeps the corpus adds the mapping",
            )),
        }
    }
}

fn refused(why: impl std::fmt::Display) -> Refusal {
    Code::ProposeRefused.refuse(why)
}

/// Why `name` is not served here though its tier is, or `None`.
pub(super) fn not_served(state: &ServerState, name: &str) -> Option<Refusal> {
    (state.drafting.is_some() && name == LOCAL_ONLY).then(|| {
        Code::CapabilityNotSupported.refuse(format!(
            "`{name}` is served only where the server and the reader \
             are on one machine. This server drafts for remote callers (`--drafts`), and what \
             lands a draft refuses a reader's words, which it cannot check. It is absent from \
             `tools/list` for the same reason."
        ))
    })
}

/// `propose` on a server that drafts. `None` where this server writes its own branch.
pub(super) fn propose(
    state: &ServerState,
    caller: &Caller,
    args: &Value,
) -> Option<Result<Value, Refusal>> {
    let drafting = state.drafting.as_deref()?;
    Some(drafted(drafting, state, caller, args))
}

fn drafted(
    drafting: &Drafting,
    state: &ServerState,
    caller: &Caller,
    args: &Value,
) -> Result<Value, Refusal> {
    let why = |e: anyhow::Error| refused(format!("{e:#}"));
    let (subject, author) = drafting.author(caller)?;
    let asked = args["draft"].as_str();
    if asked.is_some_and(|id| !draft::is_digest(id)) {
        return Err(Code::InvalidArgument.refuse(
            "draft must be an id a `propose` answer gave, which is 64 \
             lowercase hex digits",
        ));
    }
    let store = drafting.vault.open().map_err(why)?;

    let missing = crate::deps::unread(&state.root).map_err(why)?;
    if !missing.is_empty() {
        return Err(refused(format!(
            "this corpus depends on {}, not installed where this server runs, so a citation \
             into it would be drafted about as though the corpus were wrong",
            missing.join(", ")
        )));
    }
    let planned = propose::planned(&state.root).map_err(why)?;
    let dry_run = args["dry_run"].as_bool().unwrap_or(false);
    let at = (subject, planned.base.clone());
    let id = match asked {
        Some(id) => Some(id.to_string()),
        None if dry_run || planned.proposals.is_empty() => None,
        None => {
            let known = drafting.left().get(&at).cloned();
            match known {
                Some(id) => Some(id),
                None => {
                    let id = leave(state, &planned, &at.0, &author, store.as_ref()).map_err(why)?;
                    drafting.left().insert(at, id.clone());
                    Some(id)
                }
            }
        }
    };
    let status = match &id {
        None => Value::Null,
        Some(id) => {
            let settled = draft::outcome(store.drafts(), id)
                .map_err(|e| refused(format!("draft {id} was not read back: {e:#}")))?;
            let ours = drafting.left().values().any(|known| known == id);
            standing(id, settled, ours)
        }
    };
    let mut answer = super::tools::proposed(&planned.report)?;
    answer["draft"] = status;
    Ok(answer)
}

/// Build the commits in scratch and leave them in the vault. The served repository is read and
/// not written: not a ref, and not an object.
fn leave(
    state: &ServerState,
    planned: &Planned,
    subject: &str,
    author: &Committer,
    store: &dyn crate::vault::Store,
) -> Result<String> {
    let scratch = Scratch::new("draft")?;
    let repo = scratch.path().join("draft");
    // Not bare: git removes a path from an index only where there is a work tree. Nothing is
    // checked out into it.
    Git::new(scratch.path())
        .args(["clone", "-q", "--no-checkout", "--shared"])
        .arg(&state.root)
        .arg(&repo)
        .run()
        .context("making the draft's scratch clone")?;
    let commits = write::build(
        &repo,
        &planned.base,
        &planned.report.head,
        &planned.proposals,
        Some(author),
    )?;
    draft::leave(
        store.drafts(),
        &repo,
        scratch.path(),
        subject,
        &planned.base,
        &commits,
    )
    .with_context(|| format!("leaving the draft in {}", store.describe()))
}

/// The answer's `draft`: where it stands, in the contract's three states.
fn standing(id: &str, settled: Option<draft::Settled>, ours: bool) -> Value {
    let (state, branch, commit, reason, note) = match settled {
        Some(s) if s.outcome == draft::Outcome::Landed => (
            "landed",
            s.target,
            s.commit,
            None,
            "The branch exists and waits for a person to review it. Nothing is merged.".to_string(),
        ),
        Some(s) => (
            "refused",
            None,
            None,
            s.reason,
            "It will not be tried again, and no branch was made for it.".to_string(),
        ),
        None => {
            let known = match ours {
                true => "Drafted, and not landed",
                false => {
                    "No outcome is recorded under this id. This server did not draft it since \
                     it started, so a mistyped id reads the same"
                }
            };
            (
                "waiting",
                None,
                None,
                None,
                format!(
                    "{known}. No branch exists for it. A scheduled job lands it or refuses it. \
                     Call `propose` with `draft` set to this id to learn which."
                ),
            )
        }
    };
    json!({
        "id": id,
        "state": state,
        "branch": branch,
        "commit": commit,
        "reason": reason,
        "note": note,
    })
}
