# Guides

Explore a working example or build your first knowledge graph.

- [**How yidam works** Predict which links break when you rename a file.](visual-guide.md)
- [**Explore without installing** Follow links from Canyon Outlet in your browser.](https://yidam.rigp.ai/docs/main/corpora/streamflow/)
- [**Try the quickstart** Repair broken links in a sample graph.](quickstart.md)
- [**Build it by hand** Create a corpus with six files, an editor and the CLI.](first-corpus-by-hand.md)

## Work with an agent

- **Starting a project?** [Design a graph together](quickstart.md#design-a-graph-with-an-agent). Bring a question you want your graph to answer.
- **Already have a graph?** [Connect your agent](connect-an-agent.md) and check its first answer against a file.

Already know what you need? [Find a command, setting or rule in Reference](reference.md).

## Follow an agent’s work

- **Read a graph.** [Follow one query](inside-a-query.md) from the CLI and MCP to the files each reader sees.
- **Understand a search result.** [Compare semantic and keyword search](inside-retrieval.md) and see which passages fit in the context budget.
- **Review a proposed change.** [Track a draft](inside-a-proposal.md) through validation, review and merge.
- **See the whole loop.** [Watch an agent find missing units](agent-walkthrough.md) and check the next answer after reindexing.

## Resolve conflicting changes

- **Two writers edited the same node.** [Review concurrent drafts](two-agents.md) and resolve a Git conflict.
- **Git merged incompatible claims.** [Compare the evidence](when-agents-disagree.md) and see what the agents leave open.
- **A claim needs a tag.** [Choose its evidence standing](anatomy-of-a-tag.md) and check what yidam counts.
- **A source changed.** [Replay the correction](new-evidence.md#1-notice-which-source-changed) to see which advice still needs review.
- **Another repository supplied the claim.** [Check the installed citation](across-repositories.md#3-follow-the-upstream-correction), then [trace a memo back to its sources](trace-a-claim.md).

## Try a walkthrough in your field

**Runnable examples** include setup instructions near the top. Use a fresh directory for each exercise.
Open the browser link on a walkthrough to explore its graph without installing anything.

- [Which incidents share a contributing factor?](walkthroughs/incident-retrospectives.md)
- [Where does a chain of ownership break?](walkthroughs/property-research.md)
- [Which findings depend on a single document?](walkthroughs/investigative-journalism.md)
- [Does a quotation match the signed agreement?](walkthroughs/obligations-register.md)
- [Which rule was in force on a given date?](walkthroughs/rulebook-under-amendment.md)
- [How did an inventory change affect compliance?](walkthroughs/a-change-to-an-inventory.md)

**Recorded demonstration** · [Compare decisions across three venues](walkthroughs/one-role-over-many-corpora.md).
The tests create the repositories for this example. The CLI does not include them.

**Design sketches** show how you might model a domain. They include seed files for bootstrap.
Try [museum provenance](walkthroughs/museum-provenance.md) or [a support knowledge base](walkthroughs/agent-facing-knowledge-base.md).

Find more fields under **Guides → Walkthroughs**.
