# Reference

Look up a command, setting or rule while you work.

- [**Find a CLI command** Check a command’s purpose, flags and exit codes.](cli-reference.md)
- [**Configure a repository** Find defaults, file locations and environment variables.](configuration.md)
- [**Choose an MCP tool** Match a question to a tool and its response.](mcp-server.md#3-choose-the-right-tool)
- [**Diagnose a failure** Run `yidam doctor` or look up an error message.](troubleshooting.md)

[Choose a worked example](guides.md) to see the commands in use.

## Set up or update a project

- [Choose an installation method](installation.md) and [verify the active build](installation.md#verify-the-install).
- [Connect an agent](connect-an-agent.md) or [configure an editor](editor-setup.md).
- [Find the settings for search and agent access](configuration.md#common-settings).
- [Review changes between releases](upgrading.md) before you [upgrade the CLI](installation.md#upgrade).

## Read and search a graph

- [Query syntax](cli-reference.md#the-query-language) covers starting nodes, filters and typed links.
- [Index and embeddings](cli-reference.md#index-and-embeddings) covers building and updating the search index.
- [Incoming and outgoing links](cli-reference.md#what-rests-on-a-node) show which nodes depend on a claim.
- [Check the active repository](mcp-server.md#4-check-what-you-are-connected-to) if an agent sees a different graph.

## Validate and review changes

- [Look up findings, clocks, baselines and pins](vocabulary.md#checks-and-revisions).
- [Choose which checks to run before a merge](cli-reference.md#checks-and-gates).
- [Proposal rules](cli-reference.md#propose-is-deliberately-small) define what an agent may draft. [Review commands](cli-reference.md#reviewing-what-propose-drafted) cover acceptance and refusal.
- [The Git branch model](git-branch-model.md) explains where changes live during an inquiry.
- [Resolution procedure](sangha-resolution-flow.md#resolution-procedure) describes how electors settle disagreements under the [constitution](constitutional-governance.md).

## Check evidence and sharing

- [Confidence markers](vocabulary.md#claim-confidence-markers) distinguish verified claims, inferences and open questions.
- [Review intervals](configuration.md#due) determine when the corpus calls for another check.
- [Pinned dependencies](sharing-derivations.md#pinned-path-dependencies) identify which revision of another repository supplied the evidence.
- [Derivation checks](cli-reference.md#derive) test whether a memo’s citations support its intended audience.

## Define the graph

- [Graph vocabulary](vocabulary.md#the-graph) defines nodes and edges. [Repository layout](information-architecture.md) shows where to find them.
- [Ontology](ontology/what-an-ontology-is.md) explains classes and relationships. [Alignment choices](ontology/choosing-an-alignment.md) cover sharing a vocabulary with other systems.
