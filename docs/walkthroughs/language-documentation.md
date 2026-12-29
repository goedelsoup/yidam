# Language documentation walkthrough

*A documentation project can hold every recording, transcript and analysis it has ever made and
still not be able to say which of them it is allowed to publish — because the permission was
granted in a conversation and written down nowhere a machine can read.*

The corpus is
[`examples/language-documentation/`](../../examples/language-documentation/README.md) — twelve
instances across four classes, two catalog sources, two decisions, a skill, and a domain
article sealed at genesis. It is the seed set at
[`samudaya/examples/language-documentation/`](../../samudaya/examples/language-documentation/)
after a bootstrap, and every `console` block on this page is re-run against it by the test
suite.

[Browse this corpus as a page](https://goedelsoup.github.io/yidam/main/corpora/language-documentation/), with nothing installed.

<details>
<summary>Runnable example · Set up language-documentation locally</summary>

[Install the CLI](../installation.md). Start in a new, empty directory outside your projects. Use a shell with Git identity configured.

```sh
git init -q -b main language-documentation && cd language-documentation
yidam init --example language-documentation
```

Run the walkthrough commands from `language-documentation`.

</details>

## Why the words are Japanese

**The subject here is consent, and the example had to be chosen so that it asks nobody's.**
Illustrating a consent argument with a real community's recordings would be indefensible.
Inventing data in a real language that has a community and little published description is
worse in a different way: a linguist excerpting it would be quoting fabricated evidence about a
language somebody speaks.

So the words are standard Japanese — 雨 and 飴, 神 and 上, テレビ — each with the spelling,
reading and Tokyo accent any dictionary gives it. A language with a large published standard
has nothing in its dictionary words for anyone to withhold. **The sessions and the speakers are
invented**: SP-01 and SP-02 are codes for nobody, and the three sessions never took place.
Speakers appear as codes because that is what an archive actually does.

It also makes this the one example whose corpus is not in English. Three scripts, and a
romanization beside them, are a better test of a corpus's assumptions than any amount of
ASCII.

## The work, before a corpus

The material is recordings and what comes out of them: session notes, transcripts, interlinear
analyses, a lexicon, a grammar sketch. The conventions are strong — a session record carries
participants, date, place and equipment; an interlinear record carries a surface line, a
morpheme breakdown, a gloss line and a free translation; an archival deposit carries access
conditions.

Two things about that material are true at once and are usually stored very differently.

**It is data, and it accumulates in files.** A lexicon is a file. A transcript is a file.

**It is licensed, per recording, by people.** A speaker agreed to a session, on a date, for a
stated purpose. Another speaker agreed to different terms. A third agreed to recording but not
to publication of anything from it.

The second lives in a project lead's memory, in an email, and sometimes in a consent form in a
drawer. It does not travel with the transcript, so the constraint is intact exactly as long as
the person who negotiated it is still on the project.

## The ontology dialogue

Four classes, as the seed set proposed them:

```console
$ yidam graph-check
Checked 12 instances across 4 classes — all clean.

$ yidam lint
lint: 0 finding(s), no errors
```

**`elicitation`** — a recording session. Who spoke, who else was present, when, where, in what
setting, and under what agreement. Almost every property a linguist later conditions on lives
here rather than in the transcript, including whether the speaker was answering prompts or
narrating — elicited and naturalistic data carry different evidential weight for nearly any
claim, and a corpus that cannot tell them apart will average them.

**`lexeme`** — the unit a dictionary entry is about. Held separately from the attestations
supporting it and from any analysis of it — and, here, from its romanization.
雨 "rain" and 飴 "candy" are both あめ, both *ame*; a corpus keyed by romanization has one node
where the evidence has two words
([`decisions/a-lexeme-is-not-its-romanization`](../../examples/language-documentation/.yidam/decisions/a-lexeme-is-not-its-romanization.yml)).
Spelling, kana and romanization are three fields, and accent is a fourth:

```console
$ yidam query 'lexeme[romanization=ame]' --select label,properties.accent
2 result(s)
  飴 あめ ame, "candy"  ()  properties.accent=[0] heiban — a.mé, low then high, and high on a following particle
  雨 あめ ame, "rain"  ()  properties.accent=[1] atamadaka — á.me, high then low
1 step(s), 0 edge(s) walked, 5 of 12 node(s) read, ~57 token(s)
```

**`speaker`** — a person who contributed recordings, as they wish to be identified. A class,
not a field, because the questions worth asking are about a speaker *across* sessions: how a
form varies for one person over a decade, which speakers a generalisation actually rests on,
whether an analysis describes a language or an idiolect.

**`etymology`** — a proposed origin for a lexeme, with the evidence offered.

### The class that was rejected: `consent`

`speaker` is a class. **`consent` is not**, and the difference is the whole page.

Consent is a property of an **elicitation** — scoped to a session, a date, and a stated
purpose. Hoisting it to a class of its own, or to a field on `speaker`, produces a corpus
carrying one blanket permission that covers recordings it was never granted for. It would read
as *this speaker consents*, when what happened is that a person agreed to a particular
recording for a particular purpose on a particular afternoon.

The failure is not hypothetical and it is not malicious. It is what happens when a project
gains a new member who reads the field, sees a permission, and quotes a 2019 session in a 2027
publication that nobody discussed with anybody.

So the terms are on the session
([`decisions/consent-is-a-property-of-an-elicitation`](../../examples/language-documentation/.yidam/decisions/consent-is-a-property-of-an-elicitation.yml)),
and they differ from one session to the next for the same speaker:

```console
$ yidam query 'speaker~"SP-01" <-recorded- elicitation' --select label,properties.mode,properties.withheld_uses
2 result(s)
  2026-03-11, SP-01, word list  ()  properties.mode=elicited  properties.withheld_uses=The audio does not leave the project's storage: no clip of SP-01's voice is published or shared, and nothing from the session is used to train or evaluate a speech model.
  2026-03-18, SP-01 and SP-02, conversation  ()  properties.mode=naturalistic  properties.withheld_uses=No sentence from this session is quoted anywhere, in any publication, in any language. The audio does not leave the project's storage.
  anchored on speaker/sp-01.yml (0.31) — keyword search, not similarity (no_index); run `yidam embed && yidam index build` to build one
2 step(s), 2 edge(s) walked, 4 of 12 node(s) read, ~130 token(s)
```

SP-01 agreed to word-by-word citation of a word list, and a week later withheld every sentence
of a conversation. A field on SP-01 holds one of those, and whichever it holds misreports the
other.

Note `withheld_uses` sitting beside `permitted_uses`. A value of *nothing* means somebody asked
and nothing was withheld — SP-02's word list of 2026-04-02 says exactly that; a **missing** one
means nobody asked. Those are different states and the corpus has to be able to hold both — which is the same discipline the
[incident walkthrough](incident-retrospectives.md) applies to a remediation nobody checked.

## The strongest habit in the example set, at higher stakes

`examples/streamflow/README.md` names it:

> **A source, and what it does not answer.** `catalog/usgs-nwis.md` spends as much space on
> what NWIS *cannot* tell you as on what it publishes. That section is the one most often left
> out of a catalog entry and the one most worth having.

Both catalog entries here end with a section headed *What it may not be used for*. For
[the project's recordings](../../examples/language-documentation/.yidam/catalog/project-session-recordings.md)
it is per-session terms; for
[Wiktionary](../../examples/language-documentation/.yidam/catalog/wiktionary-japanese-entries.md)
it is a licence that requires attribution and share-alike, which is why the corpus paraphrases
it and never quotes it.

For a stream gage, that section is about **epistemic limits** — the record cannot tell you the
rating curve. For a fieldwork recording it is about **permission**, and the same sentence
becomes much stronger: a catalog entry recording what a source may not be used for is doing
something no folder of audio files does, and the constraint is not advisory.

**A catalog that records only what a source answers will be read as licensing everything it
does not forbid.**

This is also where the derived artifacts matter more than they look. An index is a re-encoding
of the corpus and each row carries the node's text verbatim; a bundle carries more. So a
restriction that applies to a transcript applies to every artifact computed from it — which is
exactly what [`vault push`](../artifact-vaults.md) checks before anything leaves, and what the
[journalism walkthrough](investigative-journalism.md) shows refusing a document by name.

## The augmentation that has to outlive the dialogue

This is the one seed set where an `augmentation` carries `constitutional: true`, and the flag
is the argument.

A non-constitutional augmentation shapes one bootstrap and is destroyed with `samudaya/` at the
genesis commit. Archival ethics cannot be that. **The people who agreed to these recordings are
not party to the derived repository's later decisions**, and a norm that evaporates at genesis
protects them for exactly as long as nobody has started working yet.

So the rule is sealed into the derived repository's `.yidam/constitution/` by the genesis
commit — here,
[`a-source-states-what-it-forbids.md`](../../examples/language-documentation/.yidam/constitution/a-source-states-what-it-forbids.md) — where it governs that repository's resolutions for its lifetime. `yidam samudaya-audit` flags any
constitutional augmentation before genesis and asks that it be checked against the
constitution's existing articles — a review that is a feature of this seed rather than an
obstacle to it. A rule governing a repository for its lifetime should be read by a person once.

The seed set ships the article as prose and no Rego rule beside it, and that is honest rather
than unfinished: what it governs is how a source is read, and no rule over `yidam sangha` can
see that. `yidam lint` reads `.yidam/constitution/` for rules and finds none to evaluate here.

Documentary linguistics has spent two decades building this into its archives: deposits carry
access conditions, and the CARE principles for Indigenous data governance make the point that a
permission to *hold* material is not a permission to *publish* it.

## Claims, honestly tagged

A contested etymology is the easiest case in any of these walkthroughs, because a corpus
reporting every etymology as settled is visibly wrong to any practitioner who opens it.

Here the contested origin is that of 神 *kami*, "deity". The oldest proposal derives it from
上 *kami*, "above". Against it, the man'yōgana of eighth-century Old Japanese write the second
syllable of the two words with different series of characters — 神 with the *otsu-rui* mi, 上
with the *kō-rui* — so the words were already distinct when first written. The corpus holds
both, `[inference]`, on one node tagged `[open]`:

```console
$ yidam query 'etymology' --select label,properties.claim_tag
2 result(s)
  The origin of 神 kami, "deity"  ()  properties.claim_tag=open
  テレビ terebi, clipped from テレビジョン terebijon  ()  properties.claim_tag=verified
1 step(s), 0 edge(s) walked, 2 of 12 node(s) read, ~45 token(s)

$ yidam open-questions
- [The origin of 神 kami, "deity"](.yidam/corpus/etymology/origin-of-kami-deity.yml)
```


Two proposals, both `[inference]`, and the resolution `[open]` — beside a clipping, テレビ from
テレビジョン, that is `[verified]`, so the two tags can be read against each other. Most
treatments since the two series were described take the second view, and
[`etymology/origin-of-kami-deity`](../../examples/language-documentation/.yidam/corpus/etymology/origin-of-kami-deity.yml)
says so. It records that as the state of the argument and not as a resolution: the corpus holds
no Old Japanese attestation of its own, and an etymology adopted on secondary authority is
exactly what a `[verified]` tag would hide. The action item
is legible from the claim, which is the whole reason the tag is structural rather than
editorial.

## What the seed set gives you

[`samudaya/examples/language-documentation/`](../../samudaya/examples/language-documentation/)
holds seven files:

| Kind | What it seeds |
|---|---|
| `axiom` | `elicitation`, `lexeme`, `speaker`, `etymology` — and, in `speaker`, the argument that consent is not this class |
| `hint` | every analytical claim cites the attestations it rests on |
| `constraint` | a recording's access conditions bind everything derived from it |
| `augmentation` | **`constitutional: true`** — a source states what it may not be used for, permanently |

```sh
yidam clone ../my-documentation
cp -R samudaya/examples/language-documentation/*.md ../my-documentation/samudaya/
cd ../my-documentation && yidam samudaya-audit
```

The audit will flag the constitutional augmentation for review before genesis. Read it. It is
about to become an article governing that repository for its lifetime, and that is the point.

## What this example does not show

**It does not show interlinear data.** The structure of an interlinear record is a real
convention worth knowing — surface line, morpheme breakdown, gloss line, free translation, with
the standard gloss abbreviations. This corpus holds words and no sentence, and one of its
sessions is the reason: both speakers withheld every sentence of the conversation.

**It does not model the community as a party.** Authority over material frequently rests with a
body rather than with an individual speaker, and that body's decisions are not a property of any
elicitation. Representing it properly is a genuine design problem this page does not attempt.

**It does not enforce anything.** `withheld_uses` is text, and no gate reads it.
[`skills/check-a-citation-against-its-sessions.md`](../../examples/language-documentation/.yidam/skills/check-a-citation-against-its-sessions.md)
is how a person reads it. What the
apparatus enforces is one layer down — `.yidam/private-paths` and `redistributable` on an
artifact record are machine-actionable and are what `vault push` refuses on. The prose is what a
person has to read, and this page is arguing for writing it down, not for automating it.

**No real speaker, community, session or archive appears.** The words are real and public, and
so are the conventions: the shape of an elicitation-session record, the metadata fields a
language archive requires, and the CARE principles. The sessions and the speakers are not.
