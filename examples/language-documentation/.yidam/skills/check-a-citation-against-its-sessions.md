---
name: check-a-citation-against-its-sessions
description: Before a form, a sentence or a clip leaves this repository, trace it to every session it came from and read what each one withheld.
status: built
---

# Check a citation against its sessions

Run this before anything from the corpus is quoted in a paper, a talk, a slide or a message —
and before any bundle or index of this repository is published, because an index carries every
node's text verbatim.

## 1. Find every session the thing came from

A word is linked to the sessions it was said in by `attested-in`. Follow **all** of them, not
the first: 雨 here rests on three sessions, and the terms of the strictest one govern a
citation that does not say which session it is quoting.

## 2. Read `withheld_uses` first, then `permitted_uses`

A withheld use is a refusal somebody stated, and it wins over anything else on the page.

- **A value** — including `Nothing.` — means somebody asked.
- **No value at all** means nobody asked. Do not publish from that session; go back to the
  speaker.

## 3. Read what is in neither

A use that `permitted_uses` does not name and `withheld_uses` does not refuse was **not
discussed**. It is not permitted by default, however harmless it looks. The commonest case is a
new kind of use — a talk recording, a model, a dataset release — that did not exist when the
session was agreed.

## 4. Write down the answer where the next person will see it

If the citation goes ahead, name the session by date and the speaker by code in the citation
itself. If it does not, and the reason was not already on the session, add it there — a
refusal reconstructed later from memory is the failure this corpus was built against.

`.yidam/constitution/a-source-states-what-it-forbids.md` is why this is a skill and not a
preference: it was sealed at genesis, and it binds every resolution this repository makes.
