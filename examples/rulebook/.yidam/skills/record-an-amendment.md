---
name: record-an-amendment
description: How to record an amended rule so that both the old wording and the day it was replaced stay readable.
status: built
---

# Recording an amendment

## 1. Catalog the minutes

A wording in force rests on the minutes that record its adoption. Add the entry before the node
that cites it.

## 2. Record the motion, whatever became of it

One `resolution` for each time a motion was decided. A postponed or lost motion is a node too:
it is what the record held between two meetings.

## 3. Write a new provision, and close the old one

The new wording is a new node. Its `in_force_from` is the date the motion states, or the date
of the meeting where it states none. Set the old wording's `in_force_until` to the same day,
because the end of an interval is the first day it no longer holds. Never edit the old wording.

## 4. Name the resolution

Link `adopted-by`. A wording in force without one is refused by
`constitution/a-provision-in-force-names-its-resolution.md`.

## 5. Where the motion is backdated

Follow the settlement in `sangha/resolutions/backdated-provisions.md`: record the date the
motion states and let the resolution carry the day it was adopted. What the earlier date does to
things already done is open, at `corpus/rule/effect-before-adoption.yml`. Do not answer it in a
description.
