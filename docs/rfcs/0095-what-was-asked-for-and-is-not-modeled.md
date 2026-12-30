# RFC-0095 — What was asked for and is not modeled

- **Status:** Implemented
- **Surface:** `path yidam/cli/src/cmd/fit/asked.rs`
- **Track:** I78
- **Relates to:**
  - #2135, which this answers.
  - #2130 (parent epic, the ontology is written once).
  - RFC-0080 (the ontology fit report). It compares the declarations with the instances, and
    left the comparison with the questions to #2135. This adds it to the same report.
  - RFC-0077 (`covers`). §5 keeps a count of unmatched words and never the words. §2 here
    answers its reason, and amends it for a corpus that opts in.
  - #1909 (questions raised from usage). §6 draws the line between the two.
  - RFC-0020 (what #1909 built).
  - #719 (the consumption record)
  - #1018 (its fold). This RFC reads and extends both.
  - RFC-0094 (the ontology clock). Nothing here feeds it.
- **Versioning layers touched:**
  - **Config.** `.yidam/config.toml` gains `[serve] record_words`, off by default.
  - **CLI.** `yidam fit` gains a section. No flag is added, and its exit code is still zero.
  - **Reports.** `fit --format json` gains `asked`. No field is removed or retyped.
  - **The call record.** Each line gains `reason`, `class`, `relationship` and `words`. The
    committed `.yidam/consumption.json` gains `reasoned` and `gaps`, names a question by a keyed
    digest, and records its `sources` in a shape an older binary refuses (#2552).
  - **Template.** `sadhana/config.toml` offers the key, commented out.
  - **MCP contract, SDKs, parity cases, class schema, lint, prelude, plugin.** None. No tool
    answers differently.
- **Downstream reference case:**
  - The last part of `yidam/cli/tests/suite/fit.rs`: a real server is asked for what a corpus
    does not have, and `fit` says what it was asked for.

> **Amended 2026-12-23 (#1909).** `propose` now drafts a question from two of the `gaps` codes, under
> `[propose] open_gap_after`.
> [RFC-0020](0020-proposal-surface.md#a-question-raised-from-usage) has the rule. Nothing in this RFC
> changes: the record keeps what it kept, `fit` has no threshold, and the words stay out of git.

> **Amended 2026-12-23 (#2303).** `yidam record --node <id>` finds the recorded calls that reached one
> node, by checking guesses against the digests a line already keeps. §7 has the decision. No line
> and no fold changes.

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
  reaches `.yidam/consumption.json` is codes, keyed digests, and names the corpus already had. A
  commit is for ever and travels to every clone, and no later change of mind takes it back.

**What the terms do not remove.** A list of unmatched words is a list of things people asked
about, and on a small corpus with few callers that can point at one of them. A reader of the
report sees the words, in the text and in the JSON. Whoever shares that output has shared
them. Deleting `.yidam/record/calls.jsonl` deletes every word kept. The secret of §4 is a separate file
beside it, and should stay.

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

**A question is its tool and its digest.** A line in `.yidam/record/calls.jsonl` holds a plain
SHA-256 of the call's arguments. What the fold commits is that digest **keyed**: an HMAC-SHA-256
of it, written `hmac-sha256:…`, under a secret in `.yidam/record/question.key` (#2552).

A plain digest does not hide a question that can be guessed. Anyone with the repository can hash
a surname or a property value and look for the result. The keyed one cannot be checked without the
secret, and the secret never leaves the machine that served the call. The cost is that a caller
cannot find their own question in the list either. An operator who holds the secret can.

- **The first fold with a question to key makes the secret**, from the operating system's random
  source, readable by its owner only. It first checks that git ignores the file. `fit` and
  `yidam record` read the secret where there is one and never make one.
- **A secret that cannot be read stops the command.** Replacing it would give every question a new
  id, and nothing would say so.
- **The input is the plain digest.** So a digest an older fold committed is keyed where it stands,
  without the call behind it, and gets the id a later call for that question gets.
- **A digest that is keyed already is left alone.** It may be another machine's.

What this does not do:

- **It does not join machines.** One question served from two machines, or two worktrees, is two
  questions. Copying the secret between them before either folds makes it one.
- **It does not survive losing the secret.** Repeat questions then get new ids, and their counts
  start again. `git clean -fdX` removes it, and so does deleting `.yidam/record/`.
- **It does not reach back.** A plain digest already in git history stays there.
- **It cannot tell whose plain digest it is keying.** Where two machines fold into one branch, the
  first to fold keys both machines' old digests. Fold first on the machine that recorded them.
- **It needs a filesystem with hard links**, because that is how two folds racing to make the
  secret agree on one. Elsewhere the fold fails and commits nothing.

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
committed. Its per-question counts hold across folds on one machine, and count a question once
for each secret it was served under (§4). It also said an anchor's text and a predicate's value must never be stored. They
are not.

It did not settle the words. A draft made from them would have to put them in a commit, which
§2 rules out. If #1909 wants that, it has to argue it.

### 7. Which calls reached a node

*Added 2026-12-23 (#2303).* An operator withdraws a node and asks which answers rested on it. A
`retrieve` line lists the nodes it returned. A `get_node` or `claims` line lists none.

| Route | Verdict |
|---|---|
| Record node ids for `get_node` and `claims` too | Refused |
| Look the node up in the digests already kept | **Chosen**, as `yidam record --node <id>` |
| Decline, and leave the audit trail to the agent | Refused |

**The module doc's argument stands.** It says that `get_node` returns the node its caller named, so
recording it answers *was this reached*, which `args_digest` answers already. Nothing read that
answer until now. An id the caller named is an argument, and an argument is what a line keeps only
a digest of. Recording it would put every caller's choice of node in the clear to answer about one.

**Declining would leave the corpus's owner without an answer the file holds.** The agent's operator
and the corpus's are often different people.

**The lookup reveals nothing new.** §4 says that a plain digest does not hide what can be guessed. The
file that holds one stays on the serving machine for that reason. The lookup makes those guesses for
the person who can already read the file. It tries node ids and the contract's own arguments, and
never a caller's words. It does not try the fold's keyed digests. They name only questions whose
answer held nothing, and carry no commit.

**The answer is a lower bound, and the report gives the size of the doubt.** A digest that matches
no guess says nothing. So answered calls that may have returned the node are counted by tool,
with the reason. A call is left out of that count when its digest is what asking for another
node of the corpus gives, or when its tool returns no node.

- **Guesses are read from the MCP contract.** A new argument on a matched tool fails a test until
  someone gives it values to try. A new tool fails one until someone says what its lines can show.
- **Limits and depths are a fixed list of common values.** A `claims` with `k: 7777` is counted and
  not listed.
- **An id that is not in the corpus is searched all the same.** The report says whether history has it.
  It searches for the one id given, so a renamed node needs a search for each id it had.

It is a flag on `yidam record` because that command is the reader of this file. It is not a section
of the plain report, because it needs an id to ask about.

## What this does not touch

- **`due` and `cycle`.** The `ontology` clock ranks classes by what `fit` reports about
  instances, as RFC-0094 defines it. What was asked for does not move that order.
- **`propose`.** No draft is made from a row by this RFC (#2134). #1909 has since added one.
- **`lint`.** No check reads the record. A clone and a CI runner do not have it.
- **`yidam record`.** Its plain report is as it was, and §7 adds a flag. It says how the served surface is used. `fit`
  says what the ontology lacks.
- **The MCP contract.** No answer changes, and `fit` is still not a tool.

## Migration

None is needed. A corpus that does not record sees one more line of text and an `asked` object
with two false fields.

A corpus that records starts keeping reasons at its first call on this release. Its older lines
are read as far as they go. **Its next fold commits more than the last one did**: the codes, the
names of its own classes and relationships, and the keyed digests of questions that were refused.

The digests of empty questions were committed already, in plain. The next fold replaces them with
keyed ones, and commits that even when there is no new call to count. The counts do not change.
The commits that hold the plain ones stay in history.

An older binary reads the new lines, and ignores what it does not know. **It refuses the new
fold**, for `yidam record` and for `--fold` alike, once this release has counted a call on that
branch. That is deliberate. Until #2552 a record file was known by a hash of its first line, which
holds that call's plain digest and so could be guessed at. It is now known by when that call ran,
the commit, the tool and the time taken. Two files alike in all four would be taken for one, and
that needs two servers to answer the same tool in the same second and millisecond count. An older
binary would not recognise that, and would count
the whole file again. An older binary that folds *before* this release has still commits plain
digests, and the next fold here keys them. So fold with one release. Declare
`record_words` only once every reader has this release, because an older binary refuses a
configuration key it does not know.

## Alternatives considered

- **Keep the words whenever `record` is set.** One key fewer. It would start writing callers'
  text on every server whose operator was promised otherwise, by way of an upgrade.
- **Keep a hash of each word.** It would group without revealing. A hash of a single word is
  undone by hashing a dictionary, so it protects little, and a row nobody can read is not a
  row.
- **Commit the plain digest.** This RFC did at first, and no release did so for a refused question. §4.
- **Commit no digest.** Then one stuck caller looks like many, and #1909 needs to tell them apart.
- **A salt in the repository.** Whoever can read the file can read the salt, and guess as before.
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
