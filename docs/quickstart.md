# Quickstart

Move a file in a sample knowledge graph and find the three links that break.
Undo the move. Then use `yidam rename` to move the file and update its links together.

You need a terminal and Git with your name and email configured. The example makes a local commit.
Steps 1–3 work without an agent. Step 4 covers starting your own project.

## 1. Install the CLI

On macOS or Linux, run the install script.

```sh
curl -fsSL https://raw.githubusercontent.com/goedelsoup/yidam/main/install.sh | sh
```

On Windows, [install the CLI from the ZIP](installation.md#windows). Use Git Bash for the remaining commands.

Prefer a package manager? See [Homebrew](installation.md#homebrew), [mise](installation.md#mise)
or [cargo-binstall](installation.md#cargo-binstall).

Check that your shell can find yidam.

```sh
yidam --version
```

Look for a version, a build commit and a list of features. Both the default and keyword builds support this exercise.
If your shell cannot find `yidam`, add the install directory to your `PATH`.
The script uses `~/.local/bin` by default.

## 2. Explore the streamflow example

The CLI includes a study of river flow below dams. Its files and the links between them form a **corpus**.
Each node in the study describes one concept, stretch of river or measuring station.

Start outside any existing repository. Choose a directory where `streamflow` does not exist yet.

```sh
git init -q streamflow && cd streamflow
yidam init --example streamflow
```

The example starts with a commit called `genesis: the streamflow example`.
You can compare your edits with that starting point.

Check the links with `graph-check`. Run `lint` for additional checks. Then list the nodes with open questions.

```sh
yidam graph-check
# Checked 8 instances across 3 classes — all clean.

yidam lint
# lint: 0 finding(s), no errors

yidam open-questions
# - [Base-flow separation](.yidam/corpus/concept/base-flow-separation.yml)
# - [Hydropeaking](.yidam/corpus/concept/hydropeaking.yml)
# - [Instream flow right](.yidam/corpus/concept/instream-flow-right.yml)
# - [Valley Bridge gage](.yidam/corpus/gage/valley-bridge.yml)
```

All eight nodes pass. Four contain open questions. For example,
[Base-flow separation](../examples/streamflow/.yidam/corpus/concept/base-flow-separation.yml)
records what the available evidence leaves unresolved.

Find `.yidam/corpus/concept/low-flow.yml` in your copy.
[See which files link to Low flow](visual-guide.md#the-neighborhood-of-low-flow) before you rename it.

<details>
<summary>Browse the examples online without installing yidam</summary>

- [cloud-inventory](https://goedelsoup.github.io/yidam/main/corpora/cloud-inventory/)
- [fleet-controls](https://goedelsoup.github.io/yidam/main/corpora/fleet-controls/)
- [genealogy](https://goedelsoup.github.io/yidam/main/corpora/genealogy/)
- [incidents](https://goedelsoup.github.io/yidam/main/corpora/incidents/)
- [journalism](https://goedelsoup.github.io/yidam/main/corpora/journalism/)
- [language-documentation](https://goedelsoup.github.io/yidam/main/corpora/language-documentation/)
- [obligations](https://goedelsoup.github.io/yidam/main/corpora/obligations/)
- [property](https://goedelsoup.github.io/yidam/main/corpora/property/)
- [rulebook](https://goedelsoup.github.io/yidam/main/corpora/rulebook/)
- [site-controls](https://goedelsoup.github.io/yidam/main/corpora/site-controls/)
- [streamflow](https://goedelsoup.github.io/yidam/main/corpora/streamflow/)

</details>

## 3. Find and repair broken links

Stay in `streamflow`. Rename the file with `mv`, then check the graph.
Expect this check to fail.

```sh
mv .yidam/corpus/concept/low-flow.yml .yidam/corpus/concept/low-flow-statistics.yml
yidam graph-check
```

```text
Checked 8 instances across 3 classes — 5 clean, 3 with issues:

  .yidam/corpus/concept/hydropeaking.yml
    - broken link: ./low-flow.yml
  .yidam/corpus/concept/instream-flow-right.yml
    - broken link: ./low-flow.yml
  .yidam/corpus/gage/canyon-outlet.yml
    - broken link: ../concept/low-flow.yml
Error: 3 instance(s) have issues
```

The check exits with code 1. Three other files still point to `low-flow.yml`.

Run `yidam lint` to see how the change affects the checks. Look for this excerpt.

```text
not in the baseline — introduced by this change:
  [dangling-edge] .yidam/corpus/concept/hydropeaking.yml
  ...
```

A lint baseline records findings a project already knows about.
The broken links fall outside that baseline, so `lint` reports them as new.

### Repair the links

Restore the original filename first. Then run `yidam rename` so yidam can find and update the references.

```sh
mv .yidam/corpus/concept/low-flow-statistics.yml .yidam/corpus/concept/low-flow.yml
yidam rename concept/low-flow concept/low-flow-statistics
```

```text
Renamed concept/low-flow.yml → concept/low-flow-statistics.yml
3 inbound link(s), 2 question citation(s) and 2 expected answer(s) rewritten across 5 file(s)
  ...
stage: git add -A .yidam/bench/goals.yml .yidam/bench/questions.yml ...
commit: migrate: concept/low-flow.yml → concept/low-flow-statistics.yml (3 inbound link(s), 2 question citation(s) and 2 expected answer(s) rewritten)
```

Check the graph again.

```sh
yidam graph-check
# Checked 8 instances across 3 classes — all clean.
```

**All eight nodes pass again.** The rename updated three links, two question citations and two expected answers.

Run `git status --short` to review which files changed. The `stage:` and `commit:` lines above are suggestions.
The command leaves your changes unstaged. For future renames, add `--dry-run` to preview the changes.

The exercise is complete. Leave the sample repository before starting another project.

```sh
cd ..
```

## 4. Choose how to start your own graph

Choose one route below. Start in a directory outside the sample repository.
Use a new name for each project.

For inherited guidance and continuous integration, [start with the template](#design-a-graph-with-an-agent).
`yidam overlay` refuses a project that already contains `.yidam/`.

### Build a graph by hand

[Write six files in an editor](first-corpus-by-hand.md) to learn how classes, nodes and sources fit together.
For a ready-made starting point, run these commands instead.

```sh
git init -q my-domain && cd my-domain
yidam init
yidam graph-check && yidam lint
# Checked 2 instances across 2 classes — all clean.
# lint: 0 finding(s), no errors
```

Replace the placeholders in the two classes, their nodes and the source entry.
Run the checks again before you commit. Use a subject such as `genesis: my-domain` to name your project.

### Design a graph with an agent

Use this route to choose classes and relationships together. The template also supplies checks for continuous integration.

Start outside any Git repository. Use a fresh template checkout and an unused destination.

```sh
git clone https://github.com/goedelsoup/yidam && cd yidam
yidam clone ~/my-corpus
cd ~/my-corpus
```

`yidam clone` copies the newest release of the template and records its revision in `.yidam.toml`.
That release has a `yidam` binary to download. For unreleased work, add `--ref HEAD`.
Your new repository has its own Git history.

Before the dialogue, you can put known facts and constraints in [the seed directory](../samudaya/README.md).
[Browse example seed sets](../samudaya/examples/README.md) for ideas.
Keep a copy elsewhere if you need the originals. Bootstrap removes `samudaya/` after using it.

Open `~/my-corpus` in your agent. Describe the domain and one question you want the graph to answer.
For example, “I track river flow below dams. Which stations have enough observations to estimate low flow?”

The agent reads `AGENTS.md` or `.claude/CLAUDE.md` and starts [bootstrap](bootstrap-flow.md).
In Antigravity, let the agent read the bootstrap skill as a file. The rule editor truncates it.

Decide which kinds of things to track, how they relate and what falls outside the project.
Review the proposed classes before the agent creates the first commit.

After the dialogue, check the graph and inspect the summary.

```sh
yidam graph-check
yidam status
```

`yidam status` prints the summary without editing files. Run `yidam regen status` to update the README summary.

## Keep working with your graph

<span id="connect-an-agent-to-an-existing-graph"></span>

- [Connect an agent to an existing graph](connect-an-agent.md) and check which repository it reads.
- [Check changes before committing](cli-reference.md#checks-and-gates) and [choose a commit verb](what-yidam-is.md#two-kinds-of-commits-and-no-others).
- [Import linked Markdown notes](cli-reference.md#import-notes) or [add a source from a bibliography](source-packs.md#find-and-add-a-source).
- [Choose a walkthrough in your field](guides.md#try-a-walkthrough-in-your-field).
