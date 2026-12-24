---
name: confidential-material
description: Material provided to the newsroom on terms permitting reporting and not republication.
type: other
obtained: true
retrieved: 2026-08-26
location:
  - kind: address
    value: Provided directly to the newsroom
    description: Terms recorded at the time of receipt; not obtained from a published location.
---

# Material licensed to read, not to host

The terms are the point of this entry. The newsroom may report what the document establishes
and may not republish the document. Those are two permissions: `obtained: true` says the
document was received, and the terms here say it may not leave the newsroom.

An `artifacts:` record states the second one in a form a command acts on, as
`redistributable: false` beside the document's digest. **This entry has none, because the
example does not ship the memo.** `yidam vault pull` fetches every digest the catalog names and
fails on one that no store holds. The walkthrough records a stand-in in a throwaway copy, to
show what a push then does.

## What this corpus takes from it

The **convention**: that source material arrives under terms, that the terms are recorded when
it arrives rather than reconstructed later, and that "we have it" and "we may publish it" are
separate facts.

The material is **invented**, as is everything it is said to describe.

## What it does not answer

**It is one document.** `finding/deferred-maintenance` rests on it alone, and that is a
property of the finding rather than of the document — see the finding node, which is `[open]`
for that reason and not because the document is doubted.

**Terms are not a licence you can look up.** They were agreed with a person, they are recorded
here in prose, and nothing can check them. A `redistributable: false`
record is the machine-actionable half; this paragraph is the half a person has to read. If the terms change, this entry is what
gets edited, and the commit is the record of when.
