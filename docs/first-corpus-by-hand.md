# Your first corpus, by hand

Build a small knowledge graph from six files. You’ll connect a river gauge to a concept and cite a source.
Then you’ll check the links and find an open question.

You need Git with your name and email configured, an editor and the [yidam CLI](installation.md).
Use a disposable repository for this exercise.

**Decide whether you need the full template first.**
For inherited guidance and continuous integration, [start with agent-assisted bootstrap](quickstart.md#design-a-graph-with-an-agent).
`yidam overlay` refuses repositories that already contain `.yidam/`.

To explore the same structure with placeholders, run `yidam init` in a separate Git repository.
It also creates `AGENTS.md` if the project lacks one.
Follow the steps below to write each file yourself.

---

## Identify the files

Under `.yidam/corpus/`, two kinds of files describe the graph.

| File | What it is |
|---|---|
| `<class>.ont.yml` | A **class** — the kinds of thing in your domain, and what may link to what |
| `<class>/<slug>.yml` | An **instance** — one node of that class |

The sixth file lives in `.yidam/catalog/`. It describes the source behind a claim.

---

## 1. Make the repository — one minute

```sh
mkdir tailwater && cd tailwater
git init
mkdir -p .yidam/corpus/concept .yidam/corpus/gauge .yidam/catalog
```

The first commit gives you a starting point for reviewing later edits.

---

## 2. Declare two classes — five minutes

Create the two files below. A concept describes something you want to understand.
A gauge measures it in the field.

**`.yidam/corpus/concept.ont.yml`**

```yaml
class: concept
label: Concept
description: A unit of understanding in this corpus.
properties:
  - name: claim_tag
    type: claim
    description: The evidence standing of this node.
edges:
  - relationship: relates-to
    target: concept
    direction: out
    description: A bare association between two concepts.
  - relationship: measured-by
    target: gauge
    direction: in
    description: A gauge measures this concept — authored on the gauge.
```

**`.yidam/corpus/gauge.ont.yml`**

```yaml
class: gauge
label: Gauge
description: An instrument reading a concept in the field.
properties:
  - name: station
    type: string
    description: The operator's identifier for this station.
edges:
  - relationship: measured-by
    target: concept
    direction: out
    description: The concept this gauge reads.
```

**Check the direction.** The gauge declares `measured-by` as `out`, so write the link in the gauge’s file.
The concept declares the same relationship as `in`. You can follow the link from either end.

**Mark the evidence.** The `claim` type lets yidam count `verified` as an evidence tag.
It also counts `[verified]` in prose.
[Compare the two scopes](anatomy-of-a-tag.md#the-scope-of-a-tag) before marking a whole node.

**Choose how strictly to check relationships.** By default, `lint` warns about an undeclared relationship between instances.
Set `edge_policy: exhaustive` to make it an error. A missing target fails `graph-check`.
[Compare the three relationship policies](ontology/what-an-ontology-is.md#what-a-class-declares).

---

## 3. Write three nodes — five minutes

**`.yidam/corpus/concept/low-flow.yml`**

```yaml
class: concept
label: Low flow
description: >-
  A discharge regime — the flow a channel falls to between storms. Read off
  [the stage–discharge relation](../../catalog/stage-discharge.md). [verified]
properties:
  claim_tag: verified
links:
  - target: ../concept/mixing-zone.yml
    relationship: relates-to
```

**`.yidam/corpus/concept/mixing-zone.yml`**

```yaml
class: concept
label: Mixing zone
description: >-
  Where the discharge plume stops being distinguishable from the receiving water.
  Nobody here has measured it. [open]
properties:
  claim_tag: open
links:
  - target: ../concept/low-flow.yml
    relationship: relates-to
```

**`.yidam/corpus/gauge/riffle-station.yml`**

```yaml
class: gauge
label: Riffle station
description: A stage gauge at the riffle, reporting every fifteen minutes.
properties:
  station: "03274000"
links:
  - target: ../concept/low-flow.yml
    relationship: measured-by
```

Low flow cites a source. Mixing zone carries `[open]` because the team still needs measurements.

Each `target` path starts from the file containing the link. Here `..` takes you back to the class directories.

---

## 4. Register the source — two minutes

Create a catalog entry for the source cited in `low-flow.yml`.

**`.yidam/catalog/stage-discharge.md`**

```markdown
---
name: Stage–discharge relation
description: The rating curve the low-flow figures are read off.
type: paper
obtained: true
---

Where the numbers came from.
```

The Markdown link in `low-flow.yml` points to this entry. In your own graph, include enough information to locate the source.

---

## 5. Set up editor completion (optional)

```sh
yidam schema
```

`yidam schema` writes JSON Schema files to `.yidam/schemas/`, including one per class.
Run `yidam schema --settings` to print the editor settings.
Copy them into `.vscode/settings.json` to enable property completion and class validation.

---

## 6. Check the graph

Commit the files to record your starting point. The `genesis:` subject gives `export` and `bundle` the domain name.

```sh
git add -A && git commit -m 'genesis: tailwater'
```

```sh
yidam graph-check
# Checked 3 instances across 2 classes — all clean.

yidam lint
# lint: 0 finding(s), no errors

yidam open-questions
# - [Mixing zone](.yidam/corpus/concept/mixing-zone.yml)

yidam status
# **3 nodes** · 1 open · 1 sources · claims 2v / 0i / 2o
```

Now delete the `links:` block from `low-flow.yml`. Save the file and run `yidam lint` again.
Look for this finding.

```text
ERROR [orphan-out] Node connected to nothing — 1 finding(s)
  .yidam/corpus/concept/low-flow.yml: no outgoing links
```

The check exits with code 1. Restore the link and run `yidam lint` again.
You should see zero findings.

If `yidam doctor` warns about a missing vector index, you can still use keyword search.

---

## 7. Connect an agent (optional)

To use Claude Code, register the server from the `tailwater` directory.

```sh
claude mcp add yidam -- yidam serve --mcp
```

For other clients, [register the server](connect-an-agent.md#2-register-the-server-once). Start a new session.
Ask the agent to read `gauge/riffle-station` with `get_node` and report the station number.
Compare `properties.station` with the value in `riffle-station.yml`. Check that the answer includes the leading zero in `03274000`.

## Extend the graph

- [Compare your files with the example used in the report tests](../yidam/sdks/parity/fixtures/reports/basic/repo/.yidam/).
- [Decide what belongs in a class](ontology/what-an-ontology-is.md).
- [Write another node](information-architecture.md#corpus-instance-objects) and [check your changes](cli-reference.md#checks-and-gates).
- [Practice renaming a node](quickstart.md) in a separate example repository.

If you adopt the full template later, [bootstrap a fresh repository](quickstart.md#design-a-graph-with-an-agent).
Review your existing classes against the new ones. Copy the nodes and their catalog sources together.
Run `yidam graph-check` and `yidam lint` in the destination before committing.
