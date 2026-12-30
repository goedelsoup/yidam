# What yidam is

> What you commit to shapes you.
>
> A yidam is not found. It is chosen — and in the choosing, it begins to choose back. The form
> does not complete itself. It completes *through* being held.

yidam is a template and a set of tools for building a **knowledge graph in Git**.
People and agents write claims in files, link them to evidence, and commit the reasons
they changed their minds. The body of knowledge they build together is the *corpus*.

Consider the fictional [streamflow study](visual-guide.md). A dam changes its release rules.
**Should the study pool low-flow readings from before and after the change?**

The [Canyon Outlet gage](../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml)
is the only station in the study with a record spanning the change. That makes it especially
valuable. It also makes it tempting to pool the readings into a single distribution.
The study argues for keeping the two periods separate — the dam's operating rules
help determine how low the river runs downstream.

What did the station record? What did the researchers make of it? And if they later
change their minds, what persuaded them? A living knowledge artifact keeps all three
questions within reach.

## How the repository holds an argument

In the study, the gage and [Low flow](../examples/streamflow/.yidam/corpus/concept/low-flow.yml)
each have a file. The gage file links to Low flow. The name of the relationship,
`sources-from`, tells us how to read the link — the study uses this station's record
to compute low-flow statistics.

That one link is a claim. It also gives us a way to ask a question of the whole corpus.
Which concepts draw on measurements from any gage in the study?

```sh
yidam query 'gage -sources-from-> concept' --select label
```

The query follows the links from both stations. Canyon Outlet supplies **Hydropeaking**
and **Low flow**. Valley Bridge supplies **Base-flow separation**.
[Inside a query](inside-a-query.md) follows the same question through the working tree
and a past commit.

| In Git | In the knowledge graph |
|---|---|
| A corpus file such as `gage/canyon-outlet.yml` | A node representing one thing in the study |
| A `links:` entry | A named, directional relationship between nodes |
| A commit and its message | A record of what changed and why |
| A `phase/` branch | A bounded inquiry that can proceed alongside others |
| A merge into the baseline branch | The point where the inquiry joins the shared record |

The files and their Git history are enough to reconstruct the graph at any commit.
You can read an earlier conclusion in its own words, with the evidence the authors
had linked at the time.

## Two kinds of commits, and no others

Suppose a new station log turns up. Importing it and deciding what it means for the study
are two different events. Each deserves a place in the history.

| Kind | Example commit subject |
|---|---|
| **Operational** — a pipeline step ran | `extract: transcribe the release dates from the Canyon Outlet station log` |
| **Epistemic** — the interpretation changed | `revise: split the low-flow record a month earlier to match the first release` |

The leading verb tells yidam which kind of event it is. Run `yidam log --epistemic`
to follow the argument, or `yidam log --operational` to retrace the work that supplied
its evidence. The distinction holds because the vocabulary is closed.
`yidam vocabulary` lists the verbs and `yidam lint --commits` flags unknown ones.

## What a corpus is made of

The repository keeps its knowledge under `.yidam/`.

- **`corpus/`** holds the nodes and the rules for linking them. In the study,
  `gage.ont.yml` defines the class of gages and `gage/canyon-outlet.yml` describes one instance.
- **`catalog/`** holds a record for each external source. Several nodes can cite the same source.
- **`decisions/`** records why the maintainers chose this model and how they changed it.
- **`sangha/`** records electors, positions and resolutions in repositories that use
  [collective governance](constitutional-governance.md).

Even within one file, claims can rest on different grounds. A writer marks a claim
`[verified]` when a linked, committed primary source supports it. A conclusion drawn
from verified facts carries `[inference]`. A question still under investigation carries
`[open]`. At Canyon Outlet, the recommendation to keep the periods separate is an
inference. You can accept the measurements and still dispute that judgment.

## Where the ontology comes from

Which things deserve files of their own? Which relationships can hold between them?
Your answers define the *ontology*. A study of river flow might give each gage its own
file. A study of instrument failures might need a file for each sensor installed there.

During [bootstrap](bootstrap-flow.md), an agent works through those questions with you.
You confirm the model before the agent writes the first commit. You can also
[build a small corpus by hand](first-corpus-by-hand.md) to see how the choices fit together.

## What you get for holding the discipline

Once the relationships are explicit, people and agents can follow the same paths.

- **Check a change.** `yidam graph-check` finds links that no longer resolve.
  It can tell you that the gage file is missing. Deciding whether the readings belong
  together still takes judgment.
- **Give an agent context.** `yidam pack` fits query results into a token budget and
  reports what it left out. `yidam serve --mcp` lets an agent query the corpus directly.
- **Review the history.** `yidam replay` reconstructs corpus health over time, so you
  can see when uncited nodes began to accumulate.

How much work can a query save by starting from a known concept and following its links?
[Ontology-anchored path resolution](research/system/README.md) makes the case that the
ontology can bound the depth of the search even as the corpus grows. The paper is an
early draft. You can test the claim against a committed set of goals with `yidam bench`.

## Reading on

| If you want to | Go to |
|---|---|
| Try it | [Quickstart](quickstart.md) |
| Install the CLI | [Installation](installation.md) |
| Understand the file shapes | [Information architecture](information-architecture.md) |
| Bootstrap a repository | [Bootstrap flow](bootstrap-flow.md) |
| Build connectors and calculators | [Domain computer](domain-computer.md) |
| Read the argument this is built on | [Ontology-anchored path resolution](research/system/README.md) — early draft |
| Point an agent at a corpus | [Connecting an agent](connect-an-agent.md) |
| Look up a term | [Vocabulary](vocabulary.md) |
