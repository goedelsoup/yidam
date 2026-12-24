---
name: answering-from-a-corpus
description: Use when somebody who does not keep the corpus — a customer, a caller, another team — asks a question and the answer will be sent to them from a yidam corpus, a repository with a .yidam/ directory. Reads each claim's standing and source before quoting it, says an open claim is open, and says when the corpus does not hold the answer. Triggers on "answer this customer", "reply to this ticket from the knowledge base", "what do we tell them", "draft an answer from the corpus".
---

# Answering from a corpus

The person asking cannot open the corpus. They will not see a tag, a source or the node you
read. What you send is all they get, so it has to carry what the corpus knows about its own
sentences.

Finding and reading are `reading-a-corpus`. This skill starts once you have a node in hand and
are about to say something from it. It needs only the MCP tools.

## Before you quote

1. Find the node with `retrieve`, and read it with `get_node`.
2. Call `claims` with that node, **before** you quote anything from it.
3. Answer from what `claims` returned, one claim at a time.

`standing` and `sources` are fields on `claims` and on nothing before it. A tag may sit inside
the prose that `retrieve` and `get_node` return. Nothing has parsed it for you there, and a
sentence with no tag looks the same as a checked one.

A sentence that `claims` does not return has no standing. Do not send it as a fact.

## What each standing lets you say

| `standing` | What you tell the person |
|---|---|
| `verified` | State it, and name the source. |
| `inference` | State it as a conclusion drawn from the record, not as something the record says. |
| `open` | Say it is open: nobody has settled or checked it. Do not turn it into yes or no. |

A claim with a qualifier or a `scope` holds only there. Keep those words in the answer.

## Name the source

Each claim carries `sources`, the catalog entries its node cites, and `decisions`. Name them.
They are cited by the node, not by the single sentence, so do not say a source states a line
you have not seen it state. No tool here serves a catalog entry's text. Give its name, and do
not describe what is inside it.

## When the corpus does not hold it

A search returns its nearest nodes whether or not any of them answers. **A hit is not an
answer.** Read the claims and ask whether one of them says the thing that was asked. A question
about a refund can land on a node about load, with `absence` null.

If none does, say: **the corpus does not hold this.** Then stop. Do not fill the gap from your
own knowledge, because the person will take it as the organisation's word. `open_questions`
can tell you whether it is already known to be unknown. If it is, say that too.

`check_citation` is for a claim that rests on a corpus this one depends on. Read its verdict
before you repeat the claim.

## If you think the corpus is wrong

Do not correct it in your answer. Where the server offers `doubt`, record the doubt against the
node. Either way, tell the person who keeps the corpus.

Send what the corpus holds, or hand the question to the person who keeps the corpus.
