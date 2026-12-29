# Connect an agent to your graph

Give your agent access to a local graph through the Model Context Protocol (MCP).
Then check one answer against the file it came from. Keyword search works without an index.

## 1. Choose a repository

Using only Claude Desktop? [Install the Desktop bundle](mcp-server.md#claude-desktop-as-a-bundle) and select your repository in the installer.
Then [check an answer](#3-check-an-answer).

Open a terminal in the repository that contains `.yidam/`.
If you need a sample, [create the streamflow example](quickstart.md#2-explore-the-streamflow-example).
Stop before the rename exercise.

Run these commands in the repository.

```sh
yidam --version
yidam graph-check
```

For a fresh streamflow example, expect eight nodes across three classes.
If the CLI cannot find the graph, [check the repository directory](troubleshooting.md#not-a-yidam-repository).

## 2. Register the server once

Choose one method for your client. If a plugin already registered yidam, skip to the next step.

### Use Claude Code

Run this command from the repository root.

```sh
claude mcp add yidam -- yidam serve --mcp
```

For guided workflows as well, use the [Claude Code plugin](mcp-server.md#claude-code-as-a-plugin) instead.

### Use Codex

Copy the [yidam server table](mcp-server.md#codex) into your project’s `.codex/config.toml`.
If the table already exists, check its settings before making changes.

Open the project in Codex. Check `/mcp` for yidam.
[Review project trust and binary selection](mcp-server.md#codex) if the entry is missing or points to another build.

### Use another client

Follow the instructions for [Antigravity](mcp-server.md#antigravity) or [other clients](mcp-server.md#configuring-other-clients).
For a client that runs local commands, use `yidam` with the arguments `serve` and `--mcp`.
Set the working directory to your repository or [pass its absolute path](mcp-server.md#the-working-directory-is-load-bearing).

## 3. Check an answer

Start a new session in the client. For streamflow, ask the agent this question.

> Use yidam’s `get_node` tool to read `gage/canyon-outlet`. What units does the station use? Show the field you read.

Look for a tool call and the value **cubic feet per second**.
Compare the answer with `properties.units` in [the station file](../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml).
With the CLI, you can check that same field directly.

```sh
yidam show gage/canyon-outlet --select properties.units
```

For your own graph, choose a node you recognize. Give the agent its ID and ask for a specific field.
Compare the answer with your local file.

## Resolve connection problems

- **The server fails to start.** Check that the client can find `yidam`. Check its [working directory](mcp-server.md#the-working-directory-is-load-bearing).
- **The answer describes a different graph.** Check `--root` and `YIDAM_ROOT` in the client. [Compare the server’s domain and node count](mcp-server.md#4-check-what-you-are-connected-to) with your repository.
- **The answer predates an edit.** Restart the server to [load a fresh snapshot](inside-a-query.md#three-views-of-one-edit).
- **Search reports `degraded`.** Keyword search still works. [Check why semantic search is unavailable](troubleshooting.md#serve---mcp-returns-degraded).

## Choose what the agent can do

Ask the agent to [follow a relationship](inside-a-query.md) or [find evidence for a question](inside-retrieval.md).
Reading a node needs no write permission.

Before requesting drafts, review [the repository’s write permissions](configuration.md#serve-act).
[Follow a proposed change](inside-a-proposal.md) to see what the agent can commit and what a reviewer decides.
