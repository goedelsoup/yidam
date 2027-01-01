# Design bible walkthrough

*A series canon says Ilse was thirty-one when the ferry burned. Chapter three said so too, until
it was rewritten. Both files are still there, and neither one knows about the other.*

**Design sketch.** There is no `examples/design-bible/` corpus and **no command output on this
page** — every block below is illustrative, showing the shape a corpus would take. What is
runnable is the seed set at
[`samudaya/examples/design-bible/`](../../samudaya/examples/design-bible/).

Keeping a series canon, or a game's world document, is real practice. *The Lower Reach*, its
ferry and everyone in it are invented.

## The work, before a corpus

A novelist on the fourth book of a series keeps a canon beside the manuscript. A game studio
keeps a world document beside its script. Both hold the same things: who is how old, how far
apart two towns are, what happened before what.

The canon is written once, from the chapters as they stood. Then the chapters change. A
character gets two years younger in revision, and the canon keeps the old age. Nobody opens it to
check, because it is the thing you check against.

So the question is not what the canon says. It is which of its facts cite a chapter that has
since been rewritten. A folder holding both files cannot say.

## The ontology dialogue

Bootstrap asks what the irreducible kinds are, what relates them, and what is out of scope.
Three classes, as the seed set proposes them.

**`character`.** A person in the world. The node holds what is true of them from chapter to
chapter.

**`place`.** A location the story returns to, with the facts later chapters rely on.

**`event`.** Something that happened, with a place in the order of things. It may happen on the
page or only be remembered there. Ages and alibis are distances between events, so order needs
nodes of its own.

### The class that was rejected: `scene`

It is the obvious one. A book is made of scenes, and a writer already thinks in them.

**No.** A scene is the manuscript. It is the object the corpus is about, and it is declared under
`[object] paths`. A node per scene would make the corpus a copy of the book. The copy would fall
behind on the first rewrite and go on looking like canon.

What a scene establishes is kept: an age, a distance, an order. It is written on the character,
place or event, and it cites the chapter.

## The corpus

The manuscript and the canon sit in one repository. The config says which part is the book:

```toml
# illustrative — .yidam/config.toml
[object]
paths = ["manuscript/**"]

[due]
superseded_after = 14
```

This is the form [`[object] paths`](../configuration.md#object-paths) documents. A commit that
touches only these paths is writing, and is not held to the corpus's commit vocabulary. A commit
that also changes a node is held to it.

A node states a fact and cites where the fact was made true:

```yaml
# illustrative — the shape, not a run
class: character
label: Ilse Varn
description: |
  Ilse is thirty-one when the ferry burns. [verified]
  Her mother tended the Sallow lock before her. [open]
links:
  - target: ../character.ont.yml
    relationship: instance-of
  - target: ../../catalog/chapter-03.md
    relationship: sourced-from
```

Each chapter is one catalog entry of type `document`. Its location is the chapter file, pinned to
the commit it was read at:

```yaml
# illustrative — the shape, not a run
---
name: chapter-03
type: document
description: Chapter three, the night of the fire.
location:
  - kind: file
    value: manuscript/03-the-ferry.md
    commit: 4f0c2a9b7d1e6c8a5b3f2d9e0a1c4b6d8e7f9a02
---
```

`value` is a path from the top of the repository. `commit` is the draft that was read, in full.
[Code artifacts](../rfcs/0051-code-artifact-pin.md) brought the pin in for source files, and a
chapter is a file like any other.

## Claims, honestly tagged

`[verified]` means a chapter states it. Ilse's age is on the page in chapter three, and the entry
for chapter three is what the claim rests on.

`[inference]` is the fact the chapters imply and never say. She remembers the old lock, so she
was alive before it was rebuilt. It is worth writing down and marking, because a rewrite can
break an implication without touching the sentence that looks relevant.

`[open]` is what the writer has not settled. Whether her mother tended the lock is a line in a
notebook and nothing more. It stays open until a chapter says it or the writer drops it.

## The catalog, and what it does not answer

One entry per chapter, and one for each outside source the world borrows from.

A chapter's pin answers one thing: has the file changed since it was read. It does not say which
sentence changed. A rewritten scene and a moved comma both make the file a different one.
Somebody reads the chapter again and decides.

The entry does not say the chapter is right either. A chapter can contradict an earlier one, and
both can be pinned and unchanged.

## The question a folder cannot answer

**Which canon facts rest on a chapter that changed since it was read?**

[`yidam due`](../cli-reference.md#the-practice) answers it in two steps.

The catalog clock compares each pinned chapter with the same file at the reference revision.
Where they differ, it is due. The report names the entry, the file and how many commits changed
it. It tells a person to read the file and move `commit:`. Editing the node does not clear it,
and `ttl_days` does not apply to a pinned read.
[`yidam catalog audit`](../cli-reference.md#the-practice) lists the nodes that cite the entry.

Moving the pin does not finish the work. Once `commit:` names the new draft, the `superseded`
clock takes over. With `superseded_after` set, it lists each node that cites the chapter and has
not been read since. Committing the node as `revise:` clears it, and as `fix:` does not. So the debt moves from the chapter to the facts.

The clock measures from the draft that was read, not from the last commit of the node. A writer
who edits a character for another reason has not re-read chapter three, and the catalog clock
still says so.

## What the seed set gives you

[`samudaya/examples/design-bible/`](../../samudaya/examples/design-bible/) holds six files:

| Kind | What it seeds |
|---|---|
| `axiom` | `character`, `place` and `event` as irreducible kinds |
| `constraint` | the manuscript is the object, and the corpus does not copy it |
| `hint` | a canon fact cites the chapter that states it, at the commit it was read at |
| `augmentation` | **a scene is the manuscript**, so it gets no node |

```sh
yidam clone ../my-canon
cp -R samudaya/examples/design-bible/*.md ../my-canon/samudaya/
cd ../my-canon && yidam samudaya-audit
```

A seed set seeds the discovery dialogue and does not replace it. Copy what is true of your work
and delete the rest.

## What this example does not show

**A fact that was decided and is not yet written.** A writer often settles something before any
chapter says it. No chapter states it, so no catalog entry verifies it, and no pin watches it. A
claim can rest on a decision record instead
([RFC-0091](../rfcs/0091-a-verified-claim-rests-on-a-decision-record.md)). This sketch does not
show that.

**The declarations under a gate.** The `[object]` table and the pinned entry above are written
and not run. Only a worked corpus would put them under `example_corpus`, and this page does not
promote one.

**Continuity errors themselves.** Nothing here reads prose. A pin says a chapter moved, and a
person finds out whether a fact moved with it.

**No real book, game or author appears.** The practice is real. The series, the river and Ilse
Varn are invented.
