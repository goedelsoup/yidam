# language-documentation

*A worked yidam corpus: three recording sessions, two speakers, five Japanese words, and the
terms each session was recorded under.*

Twelve instances across four classes, two catalog sources, two decision records, one skill, and
a domain article sealed into the constitution at genesis. It is the
[language-documentation seed set](../../samudaya/examples/language-documentation/) after a
bootstrap, and it is the one example whose corpus is not in English: the words are written in
kanji, hiragana and katakana, and romanized beside them.

## What is real here, and what is not

**The words are real.** 雨 and 飴, 神 and 上, テレビ: each is standard Japanese, with the
spelling, reading and Tokyo accent any dictionary gives it. None of it is a community's
material, and none of it needed anyone's permission to write down.

**The sessions and the speakers are invented.** SP-01 and SP-02 are codes for nobody, and the
three sessions never took place. What this example shows is the record a project keeps *about*
its recordings — who spoke, in what mode, and what they agreed to — and showing that does not
need a real person's voice or a real community's language. The walkthrough argues why a
language-documentation example must not invent data in a language that has a community and no
dictionary, and this is the reason the example uses a language that has both.

The etymology argument is real too: the derivation of 神 from 上, and the Old Japanese
spelling evidence against it, are both in the published literature.

## The shape of it

```text
.yidam/
  constitution/
    a-source-states-what-it-forbids.md   the seed set's constitutional augmentation
  corpus/
    speaker.ont.yml   elicitation.ont.yml                     lexeme.ont.yml   etymology.ont.yml
    speaker/          elicitation/                            lexeme/          etymology/
      sp-01             2026-03-11-sp-01-word-list              ame-rain         origin-of-kami-deity
      sp-02             2026-03-18-sp-01-sp-02-conversation     ame-candy        terebi-is-clipped
                        2026-04-02-sp-02-word-list              kami-deity
                                                                kami-above
                                                                terebi
  catalog/project-session-recordings.md
  catalog/wiktionary-japanese-entries.md
  decisions/consent-is-a-property-of-an-elicitation.yml
  decisions/a-lexeme-is-not-its-romanization.yml
  skills/check-a-citation-against-its-sessions.md
```

## What each piece is here to demonstrate

**Consent is a property of a session.**
[`decisions/consent-is-a-property-of-an-elicitation.yml`](.yidam/decisions/consent-is-a-property-of-an-elicitation.yml):
there is no `consent` class. SP-01 agreed to word-by-word citation of one session and withheld
every sentence of the next. A field on the speaker could hold one of those, and would misreport
the other.

**Withheld is not the same as unasked.** Every session carries `withheld_uses`, and one of them
says `Nothing. Asked at the end of the session.` A session with no value there would mean
nobody asked — and
[`skills/check-a-citation-against-its-sessions.md`](.yidam/skills/check-a-citation-against-its-sessions.md)
says not to publish from it.

**A source states what it may not be used for.** Both catalog entries end with that section.
For the recordings it is per-session terms; for Wiktionary it is the licence, which is why the
corpus paraphrases and never quotes it.

**A word is not its romanization.**
[`decisions/a-lexeme-is-not-its-romanization.yml`](.yidam/decisions/a-lexeme-is-not-its-romanization.yml):
雨 "rain" and 飴 "candy" are both あめ, both *ame*, and differ in accent; 神 "deity" and 上
"upper part" are both かみ, both *kami*. Spelling, kana and romanization are three fields, and
the pairs link to each other by `same-kana-as`.

**A contested etymology is one node, tagged `[open]`.** `etymology/origin-of-kami-deity`
carries the old derivation from 上, the Old Japanese spelling evidence against it, and the
statement that the corpus does not choose — and `yidam open-questions` lists it.
`etymology/terebi-is-clipped` sits beside it, `[verified]`, so the two tags can be read against
each other.

**A domain article, sealed at genesis.** `.yidam/constitution/` holds the seed set's
constitutional augmentation as prose. The seed set ships no rule for it — what it governs is
the reading of a source, which no rule over `yidam sangha` can see — so `yidam lint` has
nothing to evaluate. The [genealogy example](../genealogy/) shows an article with a rule.

## What it does not do

**It holds no recording and no sentence.** The corpus is metadata about sessions and the words
said in them. That is also why it declares nothing in `.yidam/private-paths`: there is nothing
here for it to name.

**Nothing enforces `withheld_uses`.** It is text, and no gate reads it. The skill is how a
person reads it; `redistributable: false` on an artifact, which the
[journalism example](../journalism/) carries, is what a machine refuses on.

## Running the gates

```sh
cp -R examples/language-documentation /tmp/language-documentation
cd /tmp/language-documentation && git init -q && git add -A && git commit -qm "genesis: language documentation"
yidam graph-check     # 12 instances across 4 classes — all clean
yidam lint            # 0 finding(s), no errors
yidam open-questions  # the origin of 神
```

The walkthrough is
[docs/walkthroughs/language-documentation.md](../../docs/walkthroughs/language-documentation.md).
