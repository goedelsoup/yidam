---
name: revising-a-class
description: Use when a class in a yidam repository, one with a .yidam/ directory, no longer says what its instances do, or the ontology clock is due. Reads the fit report, puts each candidate to the person, and ends in a migration, a declaration or a decision record that declines it. Runs the CLI, since no tool of the server changes a class. Triggers on "revise the ontology", "review the ontology", "yidam fit", "undeclared relationship", "should this be a class", "the ontology clock is due", "this class is wrong", "add an edge to the class", "split this class".
---

# Revising a class

A class is usually written once, early, and its instances move on without it. This is the
dialogue that brings the two back together. Every candidate ends in one of three ways: declared,
migrated, or declined on the record. **A declined candidate is a result**, not work left over.

A relationship the class does not declare is not a mistake. Under `edge_policy: characteristic`
it is allowed, and it stays allowed whatever is decided here. Nothing in this skill gates.

## Orient: a clean tree, and what this binary has

Commit or set aside every change first. Both `yidam propose` and a migration are read against
the last commit, and a migration rewrites files the person may have been editing.

Run `yidam fit --help`, `yidam migrate --help` and `yidam --version`. This skill can be newer than
the binary. Where something it names is missing:

- **No `yidam fit`:** stop. There is no report to read, so offer the upgrade.
- **No drafting:** a binary at cli/v0.33.0 or older refuses a config that holds
  `[propose] revise_class_after`. Do not add the key. Edit the class file by hand for each change
  the person accepts, and commit it as `revise:`. The rest of the dialogue is the same.
- **No migration that does what was decided:** record the decision, say that it waits on the
  upgrade, and stop there. Do not do a restructuring by hand across the instances.

The upgrade is the `upgrading-a-corpus` skill's.

## Read the report

```
yidam fit
yidam fit --class <class>
```

It lists the relationships instances author and the class does not declare, the sets a
description lists and `values:` does not, whether the class states an `edge_policy:`, and what
the class declares and nothing uses. `yidam due` names the classes furthest from their instances.
Start there, and open two or three of the instances behind a row before saying what it means.

Where the corpus has declared `[propose] revise_class_after`, run this too. It writes nothing:

```
yidam propose --dry-run
```

It drafts a class change for each row that at least that many instances support. It names what it
skipped and why, and what a record already declined. Do not raise a declined one again unless the
corpus has changed since that record. Where the key is absent, nothing is drafted. The number is
the person's to choose, so offer it and do not pick it.

## Put each candidate to the person

One class at a time. For each row, say how many instances show it, name two of them, and say what
each answer would do. Then ask. **Decide none of them yourself, and write nothing until the person
has answered.** The usual answers:

| The row | Declare it | Change the instances | Decline it |
|---|---|---|---|
| A relationship many instances author | an `edges:` entry | it is another word for one declared, or it belongs to another class | the coinages are fine as they are |
| A set listed in a description | `values:` on the property | an instance holds a value outside the set | the list was only examples |
| No `edge_policy:` stated | `edge_policy: characteristic` | nothing | the person wants the warning |
| A declaration nothing uses | keep it | remove it, or retire the class | it is there for what comes next |

`edge_policy: exhaustive` is never drafted, because use cannot show that a list is finished. If
the person says it is, that is a hand edit, and `yidam lint` then refuses every undeclared
relationship on the class.

## Record what was declined

Write the declines first, so the drafts that follow hold only what was accepted. Use one record
in `.yidam/decisions/`, with the reason in the person's words:

```yaml
id: well-near-stays-a-coinage
summary: "`near` on a well is a remark about one site and not a kind of link."
declines:
  - class: well
    edge: near
```

An entry names its `class:` with one of `edge: <relationship>`, `values: <property>` or
`edge_policy: characteristic`. Add `reviews: ontology` when the whole ontology was read, which is
what discharges the clock. Commit it as `decide:`. A decline stands until a later record names
this one under `supersedes:`.

## Declare what was accepted

```
yidam propose
```

It writes `revise:` commits to a `propose/<head>` branch and leaves the working tree alone. The
same branch can hold `open:`, `withdraw:` and `close:` commits about other findings. Go through it
with the person, who takes the commits they want. Nothing merges by itself. A drafted edge says
only what the count showed, so ask the person what the relationship means and replace that
description.

Declaring the first edge of a class can raise warnings about its other undeclared relationships,
where the class states no policy. They are rows already read. Settle them the same way.

## Migrate what belongs somewhere else

A migration moves a declaration and its instances together, so **a relationship has to be declared
before it can be moved**. Take its `revise:` commit first. Then, for each change, on a clean tree:

```
yidam migrate --dry-run --decision <record-id> move-edge <class> <relationship> <to-class>
yidam migrate --decision <record-id> move-edge <class> <relationship> <to-class>
```

Read the dry run with the person before the second line. It prints each edit and what it refuses.
A refusal is a question, such as which of two linked nodes should own the edge, and the message
names the flag that answers it. `--decision` ties the migration to the record that argues it, so
write and commit that record first. A migration does not stage or commit. Run the `git add` line it
prints, then commit each one alone, as `migrate:`, before starting the next.

`yidam migrate --help` lists the others: rename a class, an edge or a value, promote a property to
a class, split, merge, retire.

## Close the dialogue

Run `yidam lint` and `yidam graph-check`, then `yidam fit` again. Tell the person how each
candidate ended, and name any still open. A row that is still there because it was declined is
the expected answer.

## Where the reasoning is

[RFC-0096](https://goedelsoup.github.io/yidam/rfcs/0096-the-ontology-is-revised-in-a-dialogue/)
for what is drafted, what is not, and why the threshold is the corpus's. `GRAPH.md` in the prelude
has the table of migrations under "Changing a class".
