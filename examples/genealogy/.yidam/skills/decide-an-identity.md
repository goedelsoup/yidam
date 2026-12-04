---
name: decide-an-identity
description: How to decide that two records are about one person, and what to write in the person node when you have.
status: built
---

# Deciding an identity

The central labour of genealogy is saying that a baptism entry, a marriage entry and a census
line are about one person, and this corpus gives that decision a place to live: the
`person` node, tagged `[inference]`, with the argument in its description. This skill is how
the argument is made.

## 1. Find two lines that do not depend on each other

One matching name is not a line. Two records naming Ellen Marbury in one parish are as likely
to be cousins as one woman. A line is a fact that would have to be coincidence twice: the same
father named in both entries, a father-in-law in the census whose name is the bride's father in
the marriage register. `person/ellen-marbury` rests on exactly two such lines, and says which.

The two must not come from the same record. Two facts copied from one register entry are one
line, however many fields they fill.

## 2. Write what would separate the cases you ruled out

Write the alternative into the node — *a second family with the same names in the same
parish* — and say what in the records rules it out. A reader who knows of a second Marbury
family can then see at once whether your argument survives it.

## 3. Leave the disagreements where they are

An identification does not settle the records' disagreements about the person; it is what lets
you see them. The baptism and the census disagree about Ellen's birth year *because* they are
about one woman. That disagreement goes on the event, `[open]`, and the identification stays
`[inference]` whether or not it is ever resolved.

## 4. Resolve as two researchers, or not at all

This repository's constitution carries a domain article,
`.yidam/constitution/identity-needs-two-lines.md`: a sangha resolution reads the tips of at
least two electors, or `yidam lint` refuses it. An identification is a conclusion, and a
conclusion one researcher reached is that researcher's claim. If it is contested, take it to
the sangha and have a second line of research read it before it settles.
