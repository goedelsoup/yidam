# RFC-0095 — What was asked for and is not modeled

- **Status:** Implemented
- **Surface:** `path yidam/cli/src/cmd/fit/asked.rs`
- **Track:** I78
- **Relates to:**
  - #2135, which this answers, and its epic #2130 (the ontology is written once).
  - RFC-0080 (the ontology fit report). It compares the declarations with the instances, and
    left the comparison with the questions to #2135. This adds it to the same report.
  - RFC-0077 (`covers`). §5 keeps a count of unmatched words and never the words. §2 here
    answers its reason, and amends it for a corpus that opts in.
  - #1909 (the usage record), which stays open. §6 draws the line between the two.
  - #719 and #1018, the consumption record and its fold, which this reads and extends.
  - RFC-0094 (the ontology clock). Nothing here feeds it.
- **Versioning layers touched:**
  - **Config.** `.yidam/config.toml` gains `[serve] record_words`, off by default.
  - **CLI.** `yidam fit` gains a section. No flag is added, and its exit code is still zero.
  - **Reports.** `fit --format json` gains `asked`. No field is removed or retyped.
  - **The call record.** Each line gains `reason`, `class`, `relationship` and `words`. The
    committed `.yidam/consumption.json` gains `reasoned` and `gaps`.
  - **Template.** `sadhana/config.toml` offers the key, commented out.
  - **MCP contract, SDKs, parity cases, class schema, lint, prelude, plugin.** None. No tool
    answers differently.
- **Downstream reference case:**
  - The last part of `yidam/cli/tests/suite/fit.rs`: a real server is asked for what a corpus
    does not have, and `fit` says what it was asked for.

## Summary

`yidam fit` now ends with what callers asked for more than once and did not find. It has four
lists: words, undeclared names, declarations that answered nothing, and questions that keep
coming back empty. **Every row names the questions it came from, by tool and digest.**

It reads the consumption record a corpus opts into with `[serve] record`. The reasons and the
corpus's own names are kept for every corpus that records. **A caller's words are kept only
under a second key, `[serve] record_words`, and only on the machine that served them.**

## Problem

An ontology goes stale in two directions. Instances outgrow it, which RFC-0080 reports. And
people ask for what it never held, which nothing reports.

The second leaves less trace. An instance that needed a missing relationship is a file someone
can read. A question that needed a missing class is an empty answer, and the caller goes away.

Three commands touched it, and none could name it. `covers` tells the caller which words the
corpus lacks, and the record kept how many. `query` tells the caller why an answer was empty,
and the record kept that it was. `yidam record` counts the empty answers. So a corpus could
learn that eleven questions came back empty, and not that nine of them asked for one class.

## Proposal

### 1. What a line keeps

A line of `.yidam/record/calls.jsonl` gains four keys, each present on every line and null
where it does not apply:

| Key | Holds |
|---|---|
| `reason` | The `absence.code` or `rejected.code` the answer carried |
| `class` | The declared class that code is about |
| `relationship` | The declared or authored relationship that code is about |
| `words` | Under `record_words`, the names the corpus did not have. Null without the key |

A code is a word from a closed list the MCP contract freezes. It carries nothing of the
caller's.

**A class or relationship is written only when the served corpus has it.** It is read out of
the call, so it starts as text a caller typed. It is checked against the corpus first, and by
then it is a name `list_classes` gives to anyone. An alias is recorded as the class it names.

A name the corpus does not have is different. It is the caller's word and nobody else's, and
it goes to `words` with the ones `covers` could not place.

Three things a query holds are never kept, under either key: an anchor, a predicate, and a
predicate's value. A refusal over an undeclared property records the code and the class. It
does not record the property.

### 2. Whether to keep the words

RFC-0077 §5 declined to, for this reason: *the record keeps a digest of a query and never its
text, and a word from a question is part of that text.* That reason is right, and it has not
expired. A server under `--http` answers people it cannot name. One unmatched word can be a
patient's surname.

Against it stands what the count cannot do. *Two words were unmatched* gives nobody anything
to declare. The report #2135 asks for is a list of words, and no digest can be read back into
one. So a corpus that wants the list has to keep the words, and the open question is on what
terms. There are four:

- **A second key.** `[serve] record_words = true`, beside `record`. A corpus that set `record`
  was told in its own configuration file that query text is never written. An upgrade must not
  make that false. The operator who sets the second key is the one who knows who the callers
  are.
- **Only the unmatched words.** Not the question, and not the words that matched. A word the
  corpus has is a word it already publishes. What is kept is the least that can be acted on.
- **Only on the machine that served them.** They are written to `.yidam/record/calls.jsonl`,
  which the server refuses to start without ignoring.
- **Never committed.** `yidam record --fold` counts a line and leaves its words behind. What
  reaches `.yidam/consumption.json` is codes, digests, and names the corpus already had. A
  commit is for ever and travels to every clone, and no later change of mind takes it back.

**What the terms do not remove.** A list of unmatched words is a list of things people asked
about, and on a small corpus with few callers that can point at one of them. A reader of the
report sees the words, in the text and in the JSON. Whoever shares that output has shared
them. Deleting `.yidam/record/calls.jsonl` deletes every word kept.

`record_words` without `record` has nothing to write to. The server refuses to start and says
so, because an operator who set it believes something is being kept.

A corpus that sets only `record` still gets the last two lists in full. It is told how many
questions used a name that was not kept, and which key would keep it.

### 3. What recurrence is

**A row needs a second call. Rows are ordered by the days between the first call and the
last.**

#2130 asks for residence time and not level, and #2135 asked which of the two this should be.
A count answers *how many times*. One person's retry loop makes a large one in an afternoon. A
word asked twice, four months apart, was wanted across four months. The second is the better
reason to open a class file.

- **The span ends at the last call and not at today.** Nobody has to have wanted a thing since
  they last asked for it. Counting to today would age every row in a corpus nobody queries.
- **Two is not a threshold.** It is what *more than once* means. No number of days or calls is
  compiled in, and no key asks for one, since nothing is triggered by reaching it.
- **Ties go to more questions, then to more calls.** Two callers with different questions are
  stronger evidence than one asking twice. The record cannot tell callers apart, and different
  digests are the nearest it comes.

What was asked once is counted and not listed. The row says its calls, its days and its
questions, so a reader who weighs them another way can.

### 4. The four lists

| List | A row is |
|---|---|
| `words` | A word `covers` could not place, with every form of it that was asked |
| `undeclared` | A class or relationship a query named, and the corpus does not have |
| `gaps` | A code, and the declared class and relationship it is about |
| `empty` | One question that keeps coming back empty, for a reason that names no declaration |

Words are grouped by the rule `check-diff` and `covers` already use, so `hospital` and
`hospitals` are one row. A second notion of *the same word* would let the two disagree.

A question under `undeclared` is not repeated under `gaps`. Without its name kept, it is under
`gaps`, where the code and the class still say something.

**A question is its tool and its digest.** The digest is what the record has always held.
Whoever asked can compute it again, and find their question in the list. Nobody else can read
it out. That is as close as a row can come to its question without quoting it.

**A gap that has closed is not listed.** The record is about the corpus as it was. Listing a
class someone declared last week would send a reader to work already done. So the present
corpus is asked: does a declaration hold this word now, does this class have an instance now.
The closed ones are counted under `modeled_since`.

Some codes cannot be settled that way. `unlicensed-hop` is a relationship the class does not
declare, or one it declares toward another class, and the line does not hold which. Such a row
stays, and its last date is there to judge it by.

**A refusal over how a call was written is not a gap.** A query that does not parse wanted
something, and no declaration would have helped. Those are counted under `refused`. So is a
name two classes both claim, which the corpus has twice.

### 5. Where there is little or nothing to read

A zero here would read as *nobody asked*. Each case says what it is instead.

| The corpus | The section |
|---|---|
| Never recorded | Says it is not known, and names the key |
| Records, and has had no call | Says no call has been recorded yet |
| Has only the committed fold | Reads it, and says words live on the machine that served |
| Has lines or a fold from an older yidam | Counts the calls that kept no reason, and the empty questions whose calls were not counted |

In JSON the first two have no `read`. The key is absent, on RFC-0080's rule that a fact nobody
has is a key nobody writes.

The section is left out under `--class`. An undeclared word belongs to no class, so a
narrowed section could only be a partial one.

### 6. The line with #1909

#1909 asks what a corpus should *do* about what it was asked. This reports what that was.

| Here | #1909 |
|---|---|
| Which reasons a line and the fold keep | Drafts `propose` makes from them |
| Rows for a person to read, with no threshold | `[propose]`, and the count a draft needs |
| Nothing owed | Whether a gap ever puts anything on a `due` clock |

#1909 said a proposal needs a count per code and name, and that a count per digest tells one
stuck caller from many. The fold's `gaps` holds both, so #1909 can be built on what is
committed. It also said an anchor's text and a predicate's value must never be stored. They
are not.

It did not settle the words. A draft made from them would have to put them in a commit, which
§2 rules out. If #1909 wants that, it has to argue it.

## What this does not touch

- **`due` and `cycle`.** The `ontology` clock ranks classes by what `fit` reports about
  instances, as RFC-0094 defines it. What was asked for does not move that order.
- **`propose`.** No draft is made from a row (#1909, #2134).
- **`lint`.** No check reads the record. A clone and a CI runner do not have it.
- **`yidam record`.** Its report is as it was. It says how the served surface is used. `fit`
  says what the ontology lacks.
- **The MCP contract.** No answer changes, and `fit` is still not a tool.

## Migration

None is needed. A corpus that does not record sees one more line of text and an `asked` object
with two false fields.

A corpus that records starts keeping reasons at its first call on this release. Its older lines
are read as far as they go. **Its next fold commits more than the last one did**: the codes, the
names of its own classes and relationships, and the digests of questions that were refused. The
digests of empty questions were committed already.

An older binary reads the new lines and the new fold, and ignores what it does not know. If it
*folds*, it writes the file without the new counts, so fold with one release. Declare
`record_words` only once every reader has this release, because an older binary refuses a
configuration key it does not know.

## Alternatives considered

- **Keep the words whenever `record` is set.** One key fewer. It would start writing callers'
  text on every server whose operator was promised otherwise, by way of an upgrade.
- **Keep a hash of each word.** It would group without revealing. A hash of a single word is
  undone by hashing a dictionary, so it protects little, and a row nobody can read is not a
  row.
- **Commit the words with the fold.** Another clone would see them. So would everyone who ever
  clones it. The cost falls on callers who were never asked.
- **Keep the question.** The best evidence and the worst exposure. A word is enough to act on.
- **Order by count.** §3.
- **A key for how many calls make a row.** Two corpora may well want different numbers. Nothing
  happens at the number, so the ordering does the same work with nothing to configure.
- **A section of `yidam record`.** It reads the same file. But the reader deciding what to
  declare is reading `fit`, and this is the other half of what they need.
- **List closed gaps too, marked.** The list would grow for ever, and what is worth declaring
  would sit among what has been.

## Open questions

1. **Should an undeclared property be named?** It is the caller's text, like the other two, and
   it could be kept on the same terms. A property name stands nearer to a predicate's value than
   a class does, and #1909 rules the value out. It is left out until someone needs it.
2. **Is `same_word` too loose for this?** It agrees on five leading characters, so two unrelated
   words can share a row. The row lists every form, so the reader can see it.
3. **Do errors have reasons worth keeping?** A call that failed outright carries no code. It is
   counted by `yidam record` and appears nowhere here.
