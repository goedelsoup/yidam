//! The act tier: the calls that may write to the repository, and `cycle`, which reads its loop.

use serde_json::Value;

use super::refusal::{Code, Refusal};
use super::tools::internal;
use super::ServerState;

/// The `act` tier's two tools that write. `cycle`, the third, is an arm of
/// [`super::tools`]'s `read`.
///
/// # Why this is a separate function and not two more lines in that match
///
/// Every read tool answers a value and nothing else. These answer a value and, where they
/// wrote, the snapshot read after the write, which replaces the one every later call answers
/// from. Keeping them apart puts the whole of what this server may do to a repository in one
/// function, which is the thing a reviewer asks about, and lets a transport that answers many
/// calls at once give a write its turn by name
/// ([`super::tools::writes`]).
///
/// # What a write may be
///
/// `propose` and `doubt`, and nothing else. RFC-0026's invariant is the licence: *a run
/// authors operational commits directly; every epistemic commit it produces goes to a proposal
/// branch, and nothing merges itself* — and `propose` is the command built to that shape. It
/// drafts `open:`, `withdraw:` and `close:` against a `propose/<head>` branch, never onto the
/// baseline, and a person reviews the branch as commits. `doubt` (RFC-0088) writes one `open:`
/// to a `propose/doubt/<head>` branch under the same invariant, carrying a reader's words
/// where `propose` carries a finding's; [`super::doubt`] holds what it may assert. `cycle`
/// joins the tier and writes nothing at all: RFC-0029 §2.3 puts it here because the tier means
/// *addressed to an agent that can act here*, not *performs a write*, so an agent never reads
/// "here is your next act" from a surface where it cannot act.
///
/// Nothing else is reachable. There is no `merge`, no `run`, no `index-build`, and adding one
/// is a contract event under RFC-0005 rather than an arm in this match.
pub(super) fn act(
    state: &ServerState,
    caller: &super::Caller,
    name: &str,
    args: &Value,
) -> Result<(Value, Option<ServerState>), Refusal> {
    match name {
        "propose" => match super::drafts::propose(state, caller, args) {
            // A draft is left in the vault and the served corpus is not written.
            Some(drafted) => Ok((drafted?, None)),
            None => act_propose(state, args),
        },
        // The one other name [`super::tools::writes`] admits, and `dispatch` sends no other here.
        _ => super::doubt::doubt(state, args),
    }
}

/// `propose` over MCP — draft the commits the gate's findings license, onto a branch.
///
/// The CLI's own [`crate::cmd::propose::run`], called with this server's root rather than
/// re-implemented. That is `query`'s rule — a tool is a call into the CLI's traversal, not a
/// second walk — and it matters more here than anywhere it has been applied before: two
/// implementations of what a finding licenses would be two answers to what a tool may write
/// into a knowledge graph, and the disagreement would be invisible until somebody read the
/// branch.
///
/// **`dry_run` defaults to false and `force` is not offered.** A caller that wants the draft
/// without the branch asks for it; a caller that wants to replace an existing `propose/<head>`
/// is asking to discard commits nobody reviewed, and the repair — delete the branch, or merge
/// it — is a person's. The CLI keeps `--force` because a person can see what they are
/// replacing. So the refusal of a branch that already stands is rendered here from
/// [`crate::cmd::propose::write::AlreadyProposed::for_agent`], which names those repairs and
/// not the flag (#2159).
///
/// **The snapshot is reloaded after a write**, so the `get_node` the agent runs next answers
/// from the corpus this call produced. See [`ServerState::reload`] for what that changed about
/// a published promise.
fn act_propose(state: &ServerState, args: &Value) -> Result<(Value, Option<ServerState>), Refusal> {
    // Not read as absent: that would write a branch for a caller who asked a question.
    if !args["draft"].is_null() {
        return Err(Code::ProposeRefused.refuse(
            "this server writes its branch itself and leaves no drafts, so \
             there is no draft to ask about. Call it without `draft`.",
        ));
    }
    let dry_run = args["dry_run"].as_bool().unwrap_or(false);
    let opts = crate::cmd::propose::Options {
        dry_run,
        // Never from the caller. See above.
        force: false,
        format: crate::report::Format::Json,
    };
    let report = crate::cmd::propose::run(&state.root, &opts).map_err(|e| {
        // The CLI's text for this one ends "re-run with --force", which this tool does not
        // take (#2159). Every other refusal reads the same on both surfaces.
        match e.downcast_ref::<crate::cmd::propose::write::AlreadyProposed>() {
            Some(already) => Code::ProposeRefused.refuse(already.for_agent()),
            None => Code::ProposeRefused.refuse(format!("{e:#}")),
        }
    })?;
    let wrote = report.written.is_some();
    let value = proposed(&report)?;

    // Only where something was written. A dry run and a run with nothing to propose both
    // leave the corpus exactly as it was, and reloading for them would pay the startup cost
    // to arrive at the same snapshot.
    let reloaded = match wrote {
        true => Some(
            state
                .reloaded()
                .map_err(|e| Code::ProposeWroteButReloadFailed.refuse(format!("{e:#}")))?,
        ),
        false => None,
    };
    Ok((value, reloaded))
}

/// A `propose` report as the contract answers it.
pub(super) fn proposed(report: &crate::cmd::propose::ProposeReport) -> Result<Value, Refusal> {
    let mut value = serde_json::to_value(report).map_err(internal)?;
    // The CLI's report says which number licensed a usage question (#1909). The contract's
    // answer has no such field, and what is drafted reads the same without it.
    if let Some(answer) = value.as_object_mut() {
        answer.remove("open_gap_after");
    }
    Ok(value)
}

/// `cycle` over MCP — where this repository is in its loop, and what the next act is.
///
/// [`crate::cmd::cycle::read_cycle`] against this server's root. `strict` is not offered and
/// takes `false`: it is an exit code, and an exit code is a thing a scheduled job reads off a
/// process. There is no process here to exit, and the same report carries the counts a caller
/// would have branched on.
///
/// **The clocks are read live, not from the snapshot**, and the difference is deliberate: a
/// clock is a fact about the working repository — refs in flight, a source's age against
/// today, how far the index is behind HEAD — and none of it is in the corpus `ServerState`
/// loaded. A `cycle` answering from the startup snapshot would tell an agent that a phase it
/// settled this session is still in flight.
pub(super) fn act_cycle(state: &ServerState) -> Result<Value, Refusal> {
    let report = crate::cmd::cycle::read_cycle(&state.root, false, crate::dates::today_days())
        .map_err(|e| Code::CycleUnreadable.refuse(format!("{e:#}")))?;
    serde_json::to_value(&report).map_err(internal)
}
