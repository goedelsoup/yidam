# RFC-0090 — A date a node carries comes due

- **Status:** Implemented
- **Surface:** `path yidam/cli/src/cmd/due/dates.rs`
- **Track:** I73
- **Relates to:**
  - #2297, which this answers.
  - #2313 (parent epic, uses outside research).
  - RFC-0018 (the query surface). Its date comparison is the one this clock uses, unchanged.
    Its grammar is left as it is, and §Alternatives says why.
  - RFC-0065 (the template clock). The last clock added, and the precedent for a clock that
    cluster admission leaves out.
  - #1442 (a remedy is a command or a judgement). The new clock's remedy is a judgement.
  - #2307 (an obligations example). It is the first corpus expected to declare the table.
- **Versioning layers touched:**
  - **Config.** `.yidam/config.toml` gains `[[due.dates]]`, an array of tables. Absent by
    default, like every other `due` interval.
  - **CLI.** `yidam due` gains a ninth clock, `dates`. `yidam cycle` carries it in its owed
    half. `yidam cluster admit` leaves it out (§5).
  - **Reports.** `due --format json` and `cycle --format json` carry the new clock. The
    report schema's prose gains its id. No field is added, removed or retyped.
  - **Template.** `sadhana/config.toml` offers the table, commented out.
  - **SDKs and parity.** No SDK function changes. One MCP case under
    `yidam/sdks/parity/mcp/cases/cycle/` counts one more owed row.
  - **Plugin.** `starting-a-session` counts nine clocks.
  - **MCP contract, class schema, prelude.** None. The contract names no clock and counts
    none.
- **Downstream reference case:**
  - The `dates_clock` fixture in `yidam/cli/src/cmd/due/tests.rs`: three dated nodes, a
    pinned today, two named and one not.

## Summary

A corpus can now ask what is due relative to today. `[[due.dates]]` names a class, a `date`
property on it and a count of days. `yidam due` gains a ninth clock, `dates`, that names every
node whose date falls on or before today plus that count.

**The clock answers one `query`, with the date computed for you.** A date already past stays
owed until a commit moves it. Nothing in `query` changes.

## Problem

A corpus of obligations holds a renewal date as a property: `renews: 2027-03-15`, declared
`type: date`. The question its owner asks every week is which of those fall in the next ninety
days. Nothing answered it (at 0d2c32b3).

- **`query` takes a literal date.** `obligation[renews<=2027-03-15]` works, and
  `compare_dates` in `yidam/cli/src/corpus/value.rs` orders the two. There is no operand for
  today. The owner computes the date by hand and writes it into the question, every time.
- **No clock read a node's property.** `due`'s eight clocks each read an age the repository
  keeps about itself: an index, a source, a question, a phase, a citation, an ask, a list, a
  pin. A renewal date is none of those. It is a fact a node carries about the world.

`due` is where the clock already is. `read_clocks_with` in `yidam/cli/src/cmd/due.rs` takes
`today` as one argument, and every test pins it there. `query` has no clock at all.

## Proposal

### 1. The declaration

```toml
[[due.dates]]
class = "obligation"
property = "renews"
within = 90
```

- `class` is a class this corpus defines.
- `property` is a property declared `type: date`, on the class or in `universal.yml`.
- `within` is a count of days, zero or more.

All three are required. The table refuses a key it does not know, as every table in the file
does. A corpus may declare several tables, and they are read into one clock.

### 2. What is owed

The clock computes one date, the **horizon**: today plus `within`. A node of the class is owed
when `compare_dates` puts a value of the property on or before the horizon.

So the row is exactly the answer to `obligation[renews<=HORIZON]`. There is one rule for
ordering dates in this binary, and the clock adds no second one. Three consequences follow
from using it:

- **A coarse date is compared at the precision it was written to.** `renews: 2027` is owed
  once the horizon reaches 2027. That is RFC-0018's rule, and `query` gives the same answer.
- **A list of dates is one subject.** A node with three renewals is one node to open. It is
  listed on its earliest owed date.
- **The horizon itself is inside the window.** `<=`, not `<`.

A node without the property is not a subject. A value that is not a date is counted on the row
(§4).

Each subject is one line: where the node is, the property, the date, and how far off it is.

```
obligation/lease.yml — `renews` 2026-02-14, lapsed 15 day(s) ago
obligation/domain.yml — `renews` 2026-03-15, in 14 day(s)
```

A date coarser than a day has no day count, and prints as it was written. Subjects are listed
earliest first.

### 3. A lapsed date is still owed

A date already past is on or before every horizon. It stays on the row.

Leaving it out would shrink the worklist on the day a renewal was missed. That is the day the
row matters most, and the reader would see fewer subjects and take it for progress.

So nothing discharges a subject by waiting. Three things do, and each is a commit:

1. **The date moves** past the window. A renewal made is a new date.
2. **The property is removed.** The obligation no longer renews.
3. **The instance ends.** Where the class declares an `interval:`, a node whose `end` date has
   passed no longer holds. It owes nothing on a date it carried while it did, and the row
   counts it as ended.

The third rule has two limits. Both keep it from going quiet too early.

- **An end too coarse to have passed discharges nothing.** `ended: 2026` read on 1 March 2026
  says the instance ends some time this year. It ends the instance only once the year is over.
  An `end` written to the day ends it on that day, because `end` is exclusive.
- **The watched date is never its own end.** Where `property` is the interval's `end`, the
  date and the ending are one fact. A date that discharged itself by passing would be the
  shrinking worklist again, so the rule does not apply to that table.

The remedy is a person's (#1442). What a date moves to is the outcome of the act it names: a
renewal made, a filing sent. `propose` drafts nothing here. A drafted commit that bumped the
date would discharge the clock with nothing done.

### 4. States

| State | When |
|---|---|
| `undeclared` | No table. The remedy names the table. The corpus is not opened. |
| `due` | At least one subject, in any table. |
| `ok` | Every table was read, and none has a subject. |
| `unmeasurable` | No subject, and at least one table could not be read as clear. |
| `declined` | `[due.declined] dates` names a decision record, as for any clock. |

A table cannot be read as clear in three cases. The corpus defines no such class. The property
is not declared `type: date`. Or a node carries a value there that is not a date. The first
two leave the whole table unread, and the row says why. The third is counted, `1 not a date`,
beside the subjects the table did find.

**Zero owed is a claim, and the clock makes it only when it read everything.** A subject found
elsewhere still makes the clock `due`, and the detail still names what was not read.

The clock reads this repository's nodes only. A dependency's dates are for its own `due`.

### 5. Admission leaves it out

`yidam cluster admit` admits a run when a clock is due. It already leaves `template` out
(RFC-0065), because no run re-vendors. It now leaves `dates` out for the same reason.

A watched date is owed from the first day of its window until a person commits the date it
moves to. No step of a run makes that commit. Admitting on it would run the corpus on every
tick of the window, and each run would find nothing to do.

### 6. Where it sits

`dates` is the ninth clock and the last row. The eight before it keep their order, so every
count and ordinal written about them stays true. `cycle` reads it through `due`'s own reader
and carries it in the owed half.

## What this does not touch

- **`query`'s grammar.** No operand is added. A date in a query is still a literal.
- **The MCP contract.** No tool is added and no tool's answer changes shape. `cycle` over MCP
  carries one more owed row.
- **Lint.** No check is added. A `[[due.dates]]` table naming a class that does not exist is
  reported by the clock, on the row, and fails no gate.
- **Shipped examples.** None declares the table. A recorded `due` transcript over a real
  window would change with the calendar. #2307's example is where a table belongs.

## Migration & compatibility

A repository that declares nothing sees one new row, `undeclared`, and one more clock counted
as having no interval. Nothing comes due and no exit code changes.

A consumer that counted clocks sees nine. One that reads them by id is unaffected.

An older binary refuses a `config.toml` that declares the table, because `[due]` refuses a key
it does not know. Declare it after every reader of the corpus has the new binary.

## Alternatives considered

The issue named three routes. This is the second.

**A relative operand in `query`.** `obligation[renews<=today+90d]`. It reads well, and it
answers ad hoc questions the clock cannot. It lost on where a query goes after it is written.

- A query is stored. A gather keeps one in `.yidam/gathers/<name>.toml` and runs it against
  pinned bundles. `retrieve --where` takes the same predicates. `count`, `estimate`, `pack` and the MCP
  server each parse the same text. A stored query that named today would answer differently
  each day, with no commit between the two answers.
- `query --at <commit>` reads a past revision. Today would then mean either the day of the
  commit or the day of the asking, and each reading is wrong for someone.
- `query` has no clock. Every caller above would need one passed in, and every test of each
  would need to pin it. `due` already has exactly one, in one argument.

A literal date keeps a query a pure function of the commit it reads. That property is worth
more than the operand.

**Decline, and leave it to the caller.** A wrapper computes the date and calls `query`. It was
in force, and it works for one person at a shell. It fails the reader `due` exists for: a
session that asks what the corpus is owed gets no row, so nothing says a renewal is near. The
caller also has to know the precision rule to compute a correct bound, and that rule is ours.

Two smaller choices were made inside the route taken.

**A fresh age, as the other day clocks use.** `dates_after = 90` under `[due]`, with the class
and property elsewhere. Declined because the interval here is not one number for the corpus.
A lease and a domain name want different windows, so the count belongs to the table.

**Drop a lapsed date after a grace period.** Declined in §3. A number of days after which a
missed renewal stops being reported is a number nobody can choose well.

## Open questions

- **A general `except`.** `[[due.coverage]]` has one, a field and a pattern, for instances
  kept on purpose. The ended-interval rule covers the case found so far. A corpus whose
  finished obligations carry no interval has no way to leave them out but removing the date.
- **A status the class declares.** Some corpora mark an obligation `status: closed` and keep
  its dates. That is the same gap. It may be the first use of `except`.
- **A dependency's dates.** Not read. A corpus that holds obligations in one repository and
  reads them from another sees nothing here. `due` across dependencies is a larger question
  than this clock.
- **A lower bound.** The window is open to the past. A table wanting only *the next ninety
  days, and nothing lapsed* cannot say so, and §3 argues it should not. A corpus with a real
  need would be the argument for a `since`.
