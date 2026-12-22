# RFC-0077 — `covers` names the words a corpus lacks

- **Status:** Implemented
- **Commands:** `covers`
- **Surface:** `tool covers`
- **Track:** I60
- **Relates to:**
  - #1906 (no check says whether a corpus has words for a question before it is asked), whose
    experiment and three questions this answers
  - #1909 (the usage record), which owns what to do with an unmatched word. This RFC records a
    count and stops there (§5).
  - RFC-0005 (the MCP tool contract), which the tool is added to as a core-tier read tool.
  - RFC-0060 §2.5 (the embedding contract), which this does not touch: `covers` makes no
    retrieval call.
  - RFC-0076 (a node or class declares other names), the other half of the same gap. An alias
    is a name the author adds. `covers` reports the names the corpus already has.
- **Versioning layers touched:**
  - **MCP contract.** One new core-tier tool, `covers`, and one new key on every call-record
    line. A minor bump, 0.43.0 to 0.44.0.
  - **CLI.** One new command, `yidam covers "<question>"`, the twin of the tool.
  - **SDKs and parity.** No SDK function changes. The contract's own cases under
    `yidam/sdks/parity/mcp/cases/covers/` pin the answer for every server.
  - **Template.** None. No authored file changes and no lint check is added.

## Summary

`covers` takes a plain-language question and says which of its content words the corpus has a
name for. It reads names only: class names and labels, declared property names, relationships
declared or used on a link, node labels and id slugs. It never reads a description or a body. It
makes no model call and no retrieval call. The answer lists each word with whether it matched,
the kinds of name it matched, and the corpus word it matched as. `covered` is true only when
every content word matched. A pass is advisory and says so on every answer. A named unmatched
word is the output worth having.

## Problem

An agent asks `retrieve` or `query` something the corpus has no words for and gets an empty
answer. The `absence` code says the answer is empty. It does not say why, and nothing tells the
caller which word of its question the corpus never uses. `estimate` does not help, because it
takes the typed query language and not a question. The curator has the same blind spot from the
other side: a corpus can lack a term every asker uses, and nothing shows it.

## The experiment (#1906)

The issue's comment reports a trial made ahead of design, read-only, on three derived corpora:
allen-county-ohio, ohio-education-funding and one private corpus. It used 120 questions, 40 per
corpus, half meant to be answerable and half not. The checker read the corpus vocabulary and
scored each question by the share of its content words found there.

| Rule | Precision | Recall | tp / fp / fn / tn |
|---|---|---|---|
| Every content word in the vocabulary of one class and its nodes | 0.97 | 0.57 | 34 / 1 / 26 / 59 |
| Every content word somewhere in the corpus vocabulary | 0.96 | 0.92 | 55 / 2 / 5 / 58 |
| The same, leaving out 11 questions with a doubtful label | 1.00 | 0.92 | |
| Half the content words somewhere in the vocabulary | about 0.70 | | |

"Every content word is known to the corpus" is a usable signal. A looser threshold is not.

### The four caveats

The figures are optimistic, and the RFC does not rest on them.

1. **Self-written questions.** The same agent that built the checker wrote the questions, mostly
   by rephrasing node labels. Recall on questions people ask will be lower.
2. **Self-judged labels.** Whether a question was answerable is that agent's judgement, not a
   recorded outcome.
3. **A missing relationship between known words is invisible.** "Which hospital in Lima has the
   most beds?" passes when the corpus knows hospitals and Lima and holds no bed counts. This is a
   limit of the method, and it stays (§6).
4. **Undeclared link relationships were invisible in the experiment.** A relationship used on
   links but never declared in a class file caused several of the misses. The tool reads those
   names now, so the figures above understate it on this one count. That change is not measured.

## Decisions

### 1. A core tool of its own

Not a field on `retrieve`'s answer. `retrieve` runs a search, and this check should cost none.
A caller wants the answer before it spends the search, and a field on the answer arrives after.
A separate tool also leaves `retrieve`'s output schema alone. It is a read tool in the core
tier, so every server that serves `retrieve` serves it.

### 2. Not a mode of `estimate`

`estimate` takes the typed query language and says what a query would cost and return. A
question in plain language has no parse to price. Giving `estimate` a second input kind would
make its argument mean two things.

### 3. Names, not prose

Descriptions and bodies hold every word the corpus has used in passing. A vocabulary built from
them passes nearly every question and tells the caller nothing. A name is what an author made
addressable, so a question whose content words all land in names is phrased in the corpus's own
terms. The matching rule is the one `check-diff` already uses: a word matches exactly or by
`same_word`, so `hospitals` finds `hospital`.

### 4. `covered` means every content word matched

The experiment measured half-matching at about 0.70 precision against 0.96 for all-matching.
`covered` is therefore true only when there is at least one word and every word matched. The
answer still carries `share`, the matched fraction, for a caller that wants its own threshold.
It is null when there are no words: none of no words is not a share.

### 5. It reuses `query-no-terms` and adds no code; the record keeps a count

A question with no content word once stopwords are dropped answers with the existing
`query-no-terms` absence code. The closed set of codes does not grow.

The call record gains an `unmatched` key on every line. It is the count of a `covers`
question's words that matched no name, and null for every other tool. It never holds the words.
The record keeps a digest of a query and never its text, and a word from a question is part of
that text. Whether an unmatched word should be offered anywhere, and as what, is issue #1909's
to decide.

**Amended 2026-12-22 (#2135).** A corpus may now opt into keeping the words, with
`[serve] record_words`. `unmatched` is still a count, and without that key a line still holds
no word. [RFC-0095](0095-what-was-asked-for-and-is-not-modeled.md) §2 answers the reason given
here. What a word should be offered *as* is still #1909's to decide.

**Amended 2026-12-22 (#2552).** The digest a line keeps is plain, and stays on the machine that
served the call. The digest `yidam record --fold` commits is keyed under a secret that stays there
too, so that nobody can check a guessed question against it. RFC-0095 §4 says how.

## Known limits

- **It is advisory.** A pass says the words are present. It does not say the corpus can answer.
  The tool says so on every answer, and a caller must not treat `covered: true` as a promise.
- **A relationship between known words is invisible** (caveat 3).
- **A fail is not a proof either.** A corpus can discuss a subject in descriptions without ever
  naming it. The word is missing from the names, and that is all the answer claims.
- **`same_word` agrees on five leading characters.** `county` can match `country`, so a word can
  match a name that means something else. The `as` field shows the caller which corpus word was
  matched, so the caller can see the substitution and discount it.
- **The stopword list is closed and small.** A word wrongly kept costs a false unmatched the
  caller can see. A domain word wrongly dropped would vanish silently, so the list holds
  function words and question openers and nothing that could be a domain term.
- **It shipped before it was measured on real questions.** No corpus holds asked questions, because
  the call record keeps a digest and never the text. The experiment's figures are the only ones,
  and its caveats apply. The `unmatched` count is what a later measurement can start from.

## Alternatives

- **A field on `retrieve`.** Declined (§1).
- **A mode of `estimate`.** Declined (§2).
- **Reading descriptions as well as names.** Declined (§3).
- **Recording the unmatched words.** Declined here, left to issue #1909 (§5).
- **A model or an embedding to judge the question.** Declined. A deterministic answer is the
  same on every server and every build, and the experiment gave no reason it was needed.

## Compatibility

A client that does not call `covers` sees one more tool in the listing and one more key in the
call record. No tool, argument or answer of an existing tool changes. A reader of the record that
rejects unknown keys must accept `unmatched`.

## Open questions

- Whether `covered` holds up on questions people ask. That needs asked questions, and issue #1909
  decides whether the record can hold any.
