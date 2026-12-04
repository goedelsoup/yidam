---
name: project-session-recordings
description: This project's session recordings and session log — audio, the terms each session was agreed on, and what each speaker asked to be withheld.
type: dataset
obtained: true
location:
  - kind: address
    value: The project's recording store. Not in this repository, and not to be copied into it.
    description: Audio and the session log, one folder a session, under the access the project grants its own members.
---

# The project's session recordings

Three sessions with two speakers of Tokyo Japanese: two word lists and one conversation. The
session log carries, for each, the date, the mode, who spoke, and the terms read back at the
end of the session.

**The sessions and the speakers are invented.** The words are not: every form in this corpus is
standard Japanese, with the spelling and the accent a dictionary gives it, and none of it is
any community's material. What the example shows is the record a project keeps about its
recordings, and that does not need anyone's real voice to show.

## What this corpus takes from it

One node a session, carrying the session's date, mode and terms; one node a speaker, carrying a
code; and one node a word, linked to every session it was said in. No audio, no transcript, and
no sentence.

## What it does not answer

**Anything about a speaker beyond the code.** The log holds what an accent analysis would
want — age, where a speaker grew up — and none of it is copied here.

## What it may not be used for

The terms are **per session**, and they are on the session's node, not here, because they
differ from one session to the next. What they share:

- **The audio does not leave the project's store** unless a session's `permitted_uses` names
  its publication. One session does, for its word list only.
- **No sentence from the conversation of 2026-03-18 is quoted, anywhere.** Both speakers
  withheld it, and that binds every transcript, every analysis quoting it, and every bundle or
  index this repository could produce.
- **Nothing here licenses what a session did not discuss.** A use in neither
  `permitted_uses` nor `withheld_uses` was not agreed, and is not permitted by default.
