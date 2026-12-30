# RFC-0094 — The ontology comes due

- **Status:** Implemented
- **Surface:** `path yidam/cli/src/cmd/due/ontology.rs`
- **Track:** I77
- **Relates to:**
  - #2132, which this answers.
  - #2130 (parent epic, the ontology is written once).
  - RFC-0080 (the ontology fit report). It is what a review reads, and it said the interval
    would be the corpus's to declare. Its sections and its JSON are unchanged.
  - RFC-0078 (the review state of a declaration). §4 says why the clock does not read it.
  - RFC-0028 (kutens). §3 says why the `inquiry` kuten proposes no interval.
  - RFC-0090 (the `dates` clock). It took the ninth place after #2132 was written, so this
    clock is the tenth.
  - #2134 (ontology dialogue). It builds on the fit report and on this clock.
  - #2135 (questions outside the model). It builds on both too.
- **Versioning layers touched:**
  - **Config.** `.yidam/config.toml` gains `[due] ontology_after`. Absent by default, like
    every other `due` interval.
  - **CLI.** `yidam due` gains a tenth clock, `ontology`. `yidam cycle` carries it in its owed
    half. `yidam cluster admit` leaves it out (§6).
  - **Decision records.** A record may carry `reviews: ontology`. No existing record changes
    meaning.
  - **Reports.** `due --format json` and `cycle --format json` carry the new clock. The
    report schema's prose gains its id. No field is added, removed or retyped.
  - **Template.** `sadhana/config.toml` offers the key, commented out.
  - **Prelude.** `directories.md` names the marker where it describes a decision record.
  - **SDKs and parity.** No SDK function changes. One MCP case under
    `yidam/sdks/parity/mcp/cases/cycle/` counts one more owed row.
  - **Plugin.** `starting-a-session` counts ten clocks.
  - **MCP contract, class schema, kutens.** None.
- **Downstream reference case:**
  - The `ontology_clock` tests in `yidam/cli/src/cmd/due/tests.rs`: a corpus that declares the
    interval, comes due, and is discharged by a record with no class file touched.

## Summary

A corpus can now declare how long its ontology may go unread. `[due] ontology_after` is a
count of corpus commits. Past it, `yidam due` says the ontology is owed a review and names the
classes that fit their instances worst.

**A decision record marked `reviews: ontology` discharges it, whether or not a class
changed.** A corpus that declares nothing sees the count and is never due.

## Problem

An ontology is written at genesis and then rarely opened. #2130 read nineteen derived
corpora. Of about 26,900 commits after genesis, 182 touch a class file, which is 0.7%. In six
of the nineteen, the last class change falls in the first third of the history.

`yidam fit` now says where a class and its instances have parted. Nothing says when to read
it. `due` holds nine clocks (at 34d4cdee), and none of them is about the ontology.

There is a second gap under the first. A person who reads every class and decides that all of
them still hold leaves no trace. The repository after that review is the repository before it.
A clock over such a history could only be discharged by an edit, and an edit made to quiet a
clock is worse than no review.

## Proposal

### 1. The age

**The age is the count of corpus commits since the ontology was last reviewed.** Where no
review is recorded, it counts from the commit that first added a class file.

It counts commits, not days. An ontology is strained by instances written against it. A
corpus nobody has committed to for a year has written nothing its ontology could have failed
to describe. `questions_after` counts the same commits for the same kind of reason.

A corpus commit is one that touches `.yidam/corpus`. A commit to anything else is not
counted. Neither is the commit the count starts from: it is what the count is *since*, so a
review made a moment ago reads zero.

The count is of commits the review could not have seen. A branch cut before the review and
merged after it adds its commits to the age, because the review did not read them.

The row also reports the date of the last class change. It is there to be read, and it never
sets the age. §2 says why.

**A class file written in a merge commit itself is not seen.** The clock reads class changes from
`git log`, which prints none for a merge. A first class file added there does not start the count,
and a last change made there is not the date reported. What a merged branch committed is read as
usual. Reviews do not have this limit (§2).

### 2. What discharges it

A record in `.yidam/decisions/` that carries one marker:

```yaml
id: ontology-review-2027-03
summary: The ontology was read against `yidam fit`. No class changes.
reviews: ontology
context: |
  214 corpus commits since the last reading.
decision: |
  Left alone. `cites` stays undeclared on `gauge`: it is authored on three nodes.
rationale: |
  Each of the three names a one-off relation. None is a kind.
```

A review that changed a class carries the same marker, in the record that argues the change.
The two reviews discharge the clock alike, and that is the point: the clock asks whether the
ontology was read, and not whether it moved.

**#2132 leaned towards an explicit record, and the case against one is real.** It asks for a
file where an edit would do, and a marker can be written without the reading. Two cheaper
readings were weighed against it.

- **The last class change.** It needs no new act. But a typo fix in a description resets it,
  and #2130 found that 116 of the 182 class commits touch a description. It also cannot be
  discharged by a review that changes nothing, which is the outcome a sound ontology should
  usually have. A clock like that asks for an edit when it means to ask for a reading.
- **A class change with a decision beside it.** This is the reading `fit` calls
  `class-change-argued`. It rules out the typo fix. It still has no word for "read, and left
  alone", and it counts a commit that argued one property on one class as a review of all of
  them.

The marker can be written dishonestly. So can any commit. What it buys is a claim with an
author, a date and an argument, and the next reader can check it. The other two readings infer
a review from something that was not one.

**A review is dated by the first commit whose version of the record carries the marker.** A
later edit to the record is not a second review, so a typo fixed there moves nothing. Four
consequences follow:

- **Each review is a new record.** Rewriting last year's record in place does not discharge
  the clock. Decision records are permanent already, so this is their existing rule.
- **Marking an old decision is a review made by the commit that marks it.** The decision's own
  date says when something else was argued, and the clock does not read it.
- **An uncommitted marker discharges nothing**, whether the record is new or an old one just
  marked. The row says a review is waiting to be committed.
- **A review written in a merge commit counts from that merge.**

**A moved record keeps its date, and a copied one does not.** Both leave the same `id:` under a
new file name, so the id alone cannot tell them apart. What does is the old file. If it is gone
by the commit that adds the new one, the record moved and brings its date. If it still stands,
the new file is a copy, and it is a review of its own, dated by its own first marked commit.

The common copy is last year's review with its `id:` left in. Dating it to last year would
ignore a review someone just made. A move split over two commits, adding the new file first and
deleting the old one later, reads as a copy, and so as a new review.

A record that declares no `id:` is known by its file name, and renaming it dates it again.

### 3. The interval

```toml
[due]
ontology_after = 200
```

The key sits in `[due]` with the others. The clock is due once the age reaches the number. A
value of `0` reads as `1`, since nothing has happened to an ontology reviewed at `HEAD`.
Absent, the clock is `undeclared` and reports what it measured.

**The `inquiry` kuten proposes no value.** RFC-0028 lets a kuten propose an interval, and
`inquiry` proposes four. Each of the four was a number some corpus had held or argued for. No
corpus has ever held an interval for this clock, because the clock did not exist. The kuten's
own file gives the reason to wait: a number invented ahead of its evidence is believed
because it is written down.

The measurement in #2130 does not supply one either. It says how often ontologies *were*
changed, in corpora with nothing to tell them to look. That is the rate this clock exists to
question. When three members of the kuten hold the key, its standing rule replaces the
absence with their median.

### 4. Why it does not read the RFC-0078 review state

RFC-0078 derives a state for each class, edge and property: `drafted`, `attested` or
`unattested`, with the commit that last wrote it. It looks like the thing to read, and it is
not, for three reasons.

- **It moves only when the text does.** The state belongs to the commit that wrote the
  declaration. A review that leaves a class alone writes no declaration, so the state after it
  is the state before it. That is the case §2 exists for.
- **`attested` is about a signature.** It says a key the repository trusts signed the commit.
  It does not say anyone read the class since, and RFC-0078 is careful not to claim it.
- **It depends on the clone.** Two checkouts with different signing configuration derive
  different states from one history. A clock has to give the same answer in both.

The state keeps the use RFC-0080 gave it: it stands beside a declaration in `fit`, as a thing
a reviewer reads.

### 5. What to read first

A due row names the classes the fit report ranks highest, up to five. RFC-0080 lists classes
by name and ranks nothing, so the order is defined here:

1. most links under a relationship the class does not declare;
2. then most declarations nothing uses: edges no link exercises, and properties no instance
   carries;
3. then the class name.

The first key is a count of links and not a share. A class with two links, both undeclared,
has a worse share than one with sixty undeclared of a thousand. The sixty are what a reader
can learn from. Undeclared links come before unused declarations because each one is an
instance that needed a word the class lacked. An unused declaration may only be early.

A class whose instances fit it is not listed. Where every class fits, the row says so. The
review is still owed, because `fit` cannot see a class nobody wrote.

The names are the clock's `subjects`, so `cycle` hands them to the act as its `targets`. They
are also in the detail line, which is all `cycle` prints as text. The clock ranks what `fit`
reports, and `fit`'s own report does not change.

### 6. States, and who acts

| State | When |
|---|---|
| `undeclared` | No `ontology_after`. The row reports the age and the class count. |
| `due` | The age has reached the interval. It is a count of one: the ontology. |
| `ok` | The age is short of the interval. |
| `unmeasurable` | The interval is declared, and there is no class file or the history cannot be read. |
| `declined` | `[due.declined] ontology` names a decision record, as for any clock. |

A shallow or partial clone cannot be read. It would date the ontology from the boundary commit
and report a young one.

The act is a person's. An agent may read `fit` and draft the record. Whether the ontology
still holds is the judgement the record states, and no command makes it. `cluster admit`
therefore leaves this clock out, as it does `template` and `dates`: no step of a run
discharges it, so admitting on it would admit on every tick.

Nothing is gated. `due` exits zero unless `--strict` asks otherwise.

## What this does not touch

- **`yidam fit`.** Its sections, its JSON and its exit code are as they were.
- **`lint`.** No check asks for the marker, and none refuses a class change without one.
- **The phase types.** #2130 rules out a fifth. A review is a decision, and it lands with the
  `decide` verb.
- **A dependency's ontology.** Its classes are its own, and its own `due` reads them.

## Migration

None is needed. A corpus sees one more row, reading `undeclared`. `yidam due --strict` still
exits zero on it.

Declare `ontology_after` only once every reader of the repository has this release. An older
binary refuses a `config.toml` that holds a key it does not know. The marker is safe on any
release, since decision records have always allowed keys no tool reads.

A corpus that declares the key and has never recorded a review counts from its first class
file. In an old corpus that will be due at once, which is a true statement about it.

## Alternatives considered

- **Days.** A review would come due in a corpus where nothing has happened. The clocks that
  count days measure something that ages in the world, and an ontology ages by use.
- **A date in the record.** `reviewed: 2027-03-15` can disagree with the commit that holds it,
  and a date cannot be turned into a count of commits without choosing one near it.
- **The reviewed commit's sha in the record.** `asks` pins a commit this way. That commit is
  in another repository. One in this repository is lost to a squash or a rebase, and the clock
  would then have no anchor.
- **A commit verb or a trailer.** A verb would widen a closed vocabulary for one act. A
  trailer is text no report reads and a squash merge can drop. Either would also leave the
  argument with no home.
- **A file of its own**, such as `.yidam/ontology-review.yml`. It would be a second place for a
  choice to be recorded, beside the directory that exists for that.
- **One marker per class.** `reviews: [gauge, reach]` would let a review be done in parts. It
  needs an age per class and a rule for new classes. Nothing yet shows an ontology too large to
  read at one sitting.
- **Coming due on fit rather than on age.** A threshold on undeclared links is a level, and a
  number in the binary for it is the thing `due` refuses. #2130 asks for residence time.

## Open questions

1. **What interval do corpora choose?** The kuten waits on three of them.
2. **Should a review name the classes it read?** The per-class marker above is an extension of
   this one: a list whose entries are not `ontology` discharges nothing today.
3. **Does the ranking hold up?** It is argued and not measured. #2134 was expected to show whether
   the class the clock names first was the one worth opening. It is closed and did not: its
   dialogue ran over a test corpus only. This waits for a review of a real one.
