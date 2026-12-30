### A declaration's review names the agents its commit credits

**Nothing to change (#2923).** A `review` has a new optional key, `agents`.

It is a list of the `Co-Authored-By:` values that name an agent, on the commit that wrote the
declaration. `yidam graph --format json` and `yidam fit --format json` carry it. The text of
`yidam fit` prints it too. So do the edges of the MCP tool `licensed_edges`, and its contract is now
0.71.0.

**`state` keeps its three words and their meaning.** `attested` beside `agents` is a signed commit
that an agent took part in. It is not a review.

**An agent is matched by its address.** Two addresses are built in, for Claude Code and Codex.
[The configuration page](configuration.md#which-co-authors-are-agents) lists them. A person's address
is not on the list. A missing `agents` means unknown.

**What to look for.** A consumer that validates with `additionalProperties: false` against an old
copy of the schema must take the new one.
