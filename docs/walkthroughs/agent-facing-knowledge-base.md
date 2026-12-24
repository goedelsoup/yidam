# Agent-facing knowledge base walkthrough

*A customer asks whether clearing the cache will stop the double booking. Somebody on the desk
once suggested it. Nobody tried it. The person asking cannot know that, and the article that
says it reads like every other article.*

**This is a sketch.** There is no `examples/knowledge-base/` corpus and **no command output on
this page** — every block below is illustrative. What is runnable is the seed set at
[`samudaya/examples/knowledge-base/`](../../samudaya/examples/knowledge-base/).

What this page says the server returns is checked by a test over a different corpus, the
incidents example:
`journey_smoke_a_third_party_question_finds_standing_and_source_on_claims` in
[`session_journeys.rs`](../../yidam/cli/tests/suite/session_journeys.rs).

Running a support desk with a knowledge base is real practice. *Pellam*, the room-booking
product here, is invented.

## The work, before a corpus

A support desk answers the same questions many times. It writes the answers down, as articles
or saved replies. An agent put in front of them can find the right one and send it.

The person who receives it is a third party. They did not write it, cannot open the file
behind it and cannot tell which sentences anybody checked. An article mixes what was
reproduced, what was guessed from three tickets and what was suggested once. All of it is
written in the same voice.

So finding the article is not the hard part. Knowing what each sentence in it is worth is.

## The ontology dialogue

Bootstrap asks what the irreducible kinds are, what relates them, and what is out of scope.
Three classes, as the seed set proposes them.

**`behaviour`.** What the product does, stated for a named version.

**`fault`.** A way the product goes wrong that the desk knows about, described as a customer
would describe it.

**`remedy`.** Something the desk can tell a person to do. It names what it answers, and it has
its own standing.

### The class that was rejected: `answer`

It is the obvious one. Questions come in and answers go out, so store the answers.

**No.** An answer is what the agent composes at the time. A stored answer is a claim with no
standing and no source, which is the thing the corpus exists to prevent.

What the reply would have said is kept. It goes on the behaviour, fault or remedy it is about,
tagged and cited.

## Claims, honestly tagged

```yaml
# illustrative — the shape, not a run
class: remedy
label: Clear the local cache
description: |
  The desk suggested clearing the cache against the double booking. [verified]
  It may help, because the stale slot list is read from it. [inference]
  It stops the double booking. [open]
links:
  - target: ../remedy.ont.yml
    relationship: instance-of
  - target: ../../catalog/ticket-record.md
    relationship: sourced-from
```

`[verified]` here is narrow: the suggestion was made, and the ticket record shows it.
`[inference]` is the reason somebody thought it would work. `[open]` is the sentence the
customer is asking about.

## What the agent holds when it answers

A connected agent finds with `retrieve`, reads with `get_node` and asks `claims` about the
node. [Connecting an agent](../mcp-server.md) lists the tools.

**Standing and sources are fields only on `claims`.** A tag may appear inline in the prose the
earlier calls return, and nothing has parsed it for the caller. `claims` returns each tagged
sentence with its `standing`, and with the catalog entries its node cites as `sources`. A
sentence with no tag is not returned as a claim at all.

**A hit is not an answer.** A search returns its nearest nodes whether or not one of them
answers. Over the incidents example, a question about a refund still returns hits, and no
claim in that corpus mentions one.

The server composes no answer and grades none. What to do with a standing is a habit the agent
has to have. The plugin's
[`answering-from-a-corpus`](../../yidam/plugin/skills/answering-from-a-corpus/SKILL.md) skill
states it: read the standing before quoting, say that `[open]` is open, name the source, and
say *the corpus does not hold this* when it does not.

So the honest reply to the question at the top has three parts. The desk has suggested clearing
the cache. Why it might work is a conclusion. Whether it works is not known.

## The question a folder cannot answer

**Of what we would tell this person, what has nobody checked?**

A folder of articles can return the article. It cannot return the standing of one sentence in
it, because nothing in the folder records it. `claims` with the node answers it for one reply.
`open_questions` answers it for the desk: what is already known to be unknown, before anybody
asks.

## What the seed set gives you

[`samudaya/examples/knowledge-base/`](../../samudaya/examples/knowledge-base/) holds six files:

| Kind | What it seeds |
|---|---|
| `axiom` | `behaviour`, `fault` and `remedy` as irreducible kinds |
| `constraint` | every sentence a customer could be sent carries a claim tag |
| `hint` | a workaround somebody suggested and nobody tried is open |
| `augmentation` | **an answer is composed when asked**, so it gets no node |

```sh
yidam clone ../my-desk
cp -R samudaya/examples/knowledge-base/*.md ../my-desk/samudaya/
cd ../my-desk && yidam samudaya-audit
```

A seed set seeds the discovery dialogue and does not replace it. Copy what is true of your work
and delete the rest.

## What this example does not show

**An agent sending a correction back.** A reading agent can record a doubt against a node with
[`doubt`](../mcp-server.md), where the corpus opts into writes
([#2304](https://github.com/goedelsoup/yidam/issues/2304)). That is a branch for a person to
read. It corrects nothing, and this page does not run it.

**Which answers rested on a node since withdrawn.** An operator would ask this after finding a
claim was wrong. Where the server keeps a record,
[`yidam record --node <id>`](../cli-reference.md#serving-the-domain-computer) lists the calls that
returned the node or asked for it, through `retrieve`, `get_node` or `claims`. This page does not
run it. The list is a lower bound. A `claims` with no filter may have returned the node, and the
record cannot say, so such calls are counted and not listed. It also names calls and not replies.
Which customer got which answer is for the agent to keep.

**The text of a source.** `claims` names a catalog entry by its path. No tool serves what the
entry says, so the agent can name a source and cannot quote it.

**Whether the agent obeys.** A skill is prose an agent reads. The test checks what the server
returns and not what a model says with it.

**No real product or company appears.** The practice is real. Pellam and its faults are
invented.
