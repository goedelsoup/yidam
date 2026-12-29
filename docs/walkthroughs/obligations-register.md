# Obligations register walkthrough

*A small organisation can hold every agreement it has signed and still not be able to say what
it owes in the next quarter, or whether the register it keeps says what the contract says.*

The corpus is [`examples/obligations/`](../../examples/obligations/README.md) — thirteen
instances across three classes, four signed agreements whose bytes ship with it, and the four
checks this page is about: a **quotation** property, an **interval** class, an **edge
cardinality**, and a **date compared by order**. Every transcript is output from a run against
it.

[Browse this corpus as a page](https://goedelsoup.github.io/yidam/main/corpora/obligations/), with nothing installed.

<details>
<summary>Runnable example · Set up obligations locally</summary>

[Install the CLI](../installation.md). Start in a new, empty directory outside your projects. Use a shell with Git identity configured.

```sh
git init -q -b main obligations && cd obligations
yidam init --example obligations
```

Run the walkthrough commands from `obligations`.

</details>

## The work, before a corpus

An organisation signs a lease, a grant agreement and a printing contract. Each carries a few
duties that fall due on a date — a notice of renewal, an insurance certificate, an interim
report — and the usual instrument is a spreadsheet with a row per duty and a column for the
date.

The spreadsheet answers *what is due* and cannot answer the question that makes it dangerous:
**does the row say what the contract says?** Somebody retyped a clause, or counted thirty days
from the wrong day, or read the renewed lease's date off the old one. The row looks exactly as
authoritative as a correct one, and the only check is somebody reading the contract again.

There is a second, quieter failure. Two leases for one landlord can both be in force on a
spreadsheet, because a spreadsheet has no idea that a renewal replaces and does not add.

## The ontology dialogue

Three classes survived the dialogue: `party`, `agreement` and `obligation`. One did not, and a second proposal, a `status` on an obligation, was refused in [`decisions/an-obligation-has-no-status.yml`](../../examples/obligations/.yidam/decisions/an-obligation-has-no-status.yml).

> **Proposed:** a `clause` class between an agreement and an obligation. An agreement has
> clauses; a clause creates an obligation. That is how the documents are laid out.
>
> **Rejected.** A clause node would hold the clause's words as text, and the same words are
> already in the catalog's copy of the signed document. The node would be a second copy with
> nothing to say it is a copy. A quotation is checked against the document's bytes; a text
> property is not. See
> [`decisions/a-clause-is-not-a-class.yml`](../../examples/obligations/.yidam/decisions/a-clause-is-not-a-class.yml).

What each class carries is what a check needs:

- `obligation.clause` is `type: quotation` — the words, and the catalog entry they come from.
- `obligation.due` is `type: date`, so a query can compare it by order.
- `obligation -arises-under-> agreement` has `cardinality: one`.
- `agreement` declares an `interval` — `effective` to `expires` — and is `exclusive_over: with`:
  no two agreements with one counterparty may be in force on the same day.

## The corpus

Three parties, four agreements, six obligations.

```console
$ yidam graph-check
Checked 13 instances across 3 classes — all clean.
```

An agreement's `expires` is the day **after** its last day, because an interval's end is the
first day it no longer holds. The renewed lease begins on the day the first one expires, and
that is not an overlap.

## Quoting the contract

The clause is not typed into the register; it is *quoted from* the signed agreement, and the
register can say whether it still matches. The bytes of each agreement are in the repository's
`vault/` — they are invented, which is why they can be — and the corpus names that store as its
only vault:

```console
$ yidam vault list
default
  url       file:///tmp/obligations/vault
  audience  The contracts office, and the trustees it reports to. A signed agreement names a counterparty and its terms.
  holds     everything
  routed    4 artifacts the corpus names
  store     ready

  cache     .vault-cache
```

A fresh copy has not fetched them. Until it has, the lint says what it could not check, and
says it as information and not as a pass:

```console
$ yidam lint

INFO [quotation-unchecked] A quotation whose artifact cannot be read here — 6 finding(s)
  .yidam/corpus/obligation/grant-final-report.yml: `clause` quoting `arts-grant-2026`: the artifact 0ca52d06733c… is not in this machine's vault cache — `yidam vault pull` fetches it
  .yidam/corpus/obligation/grant-interim-report.yml: `clause` quoting `arts-grant-2026`: the artifact 0ca52d06733c… is not in this machine's vault cache — `yidam vault pull` fetches it
  .yidam/corpus/obligation/lease-further-renewal-notice.yml: `clause` quoting `studio-lease-renewal-2026`: the artifact 84465ca37f3e… is not in this machine's vault cache — `yidam vault pull` fetches it
  .yidam/corpus/obligation/lease-insurance-certificate.yml: `clause` quoting `studio-lease-renewal-2026`: the artifact 84465ca37f3e… is not in this machine's vault cache — `yidam vault pull` fetches it
  .yidam/corpus/obligation/lease-renewal-notice.yml: `clause` quoting `studio-lease-2023`: the artifact 0604f8c42fed… is not in this machine's vault cache — `yidam vault pull` fetches it
  .yidam/corpus/obligation/print-price-review.yml: `clause` quoting `print-services-2025`: the artifact a3c956fa02ec… is not in this machine's vault cache — `yidam vault pull` fetches it
lint: 6 finding(s), no errors
```

Fetch them into this machine's cache, which is what `yidam vault pull` is for, and read again:

<!-- transcript-setup -->
```sh
export YIDAM_CACHE_DIR=.vault-cache
```

```console
$ yidam vault pull
fetched 0ca52d06733c28e5c93547b77eb293935faf7e959e5b54221b42ccd8847d970e from `default` (.yidam/catalog/arts-grant-2026.md)
fetched a3c956fa02ec8a97eb4214ea9c384295f3931f47933cea66c16d0324df428125 from `default` (.yidam/catalog/print-services-2025.md)
fetched 0604f8c42feda1b8109c7f16d645acabc9c1c7cf4f0907b87aa6950433f80592 from `default` (.yidam/catalog/studio-lease-2023.md)
fetched 84465ca37f3e7a345cb9996d34db8572d5ee9789ac884b2bfa9e02e4cbecb83a from `default` (.yidam/catalog/studio-lease-renewal-2026.md)

4 artifacts named by the corpus; 4 fetched; 0 already cached; 0 unavailable
```

```console
$ yidam lint
lint: 0 finding(s), no errors
```

The six quotations are now checked against the signed text, and nothing is left to report at
any severity. That is the state the example ships in, and the three breaks below are each a
departure from it.

## Breaking it, and what each break says

**Retype a clause.** The renewal-notice date is changed from 31 December 2025 to 31 January
2026 — a plausible slip, and the register would have carried it silently.

<!-- transcript-setup -->
```sh
perl -pi -e 's/not later than 31 December 2025/not later than 31 January 2026/' .yidam/corpus/obligation/lease-renewal-notice.yml
```

```console
$ yidam lint

ERROR [quotation-span-drift] A quotation's span is not in the artifact it names — 1 finding(s)
  .yidam/corpus/obligation/lease-renewal-notice.yml: `clause` quoting `studio-lease-2023`: "written notice of renewal to the Landlord not later than 31 …" is not in artifact 0604f8c42fed…

not in the baseline — introduced by this change:
  [quotation-span-drift] .yidam/corpus/obligation/lease-renewal-notice.yml

run `yidam lint --bless` to record the current state as the new baseline.
Error: lint: 1 introduced, 0 expired, 0 stale
```

`quotation-span-drift` is an error. The lines after it are the baseline ratchet, which reports
what this change introduced against the clean state above. The repair is to read the contract and copy the words
again. It is never to edit the span until the check goes quiet.

<!-- transcript-setup -->
```sh
git checkout -- .
```

**Link an obligation to two agreements.** A duty arises under one document, so the question
"which one says so" has one answer.

<!-- transcript-setup -->
```sh
printf '  - target: ../agreement/arts-grant-2026.yml\n    relationship: arises-under\n' >> .yidam/corpus/obligation/lease-renewal-notice.yml
```

```console
$ yidam lint

ERROR [edge-cardinality-exceeded] Instance links to more nodes than its class's edge bound allows — 1 finding(s)
  .yidam/corpus/obligation/lease-renewal-notice.yml: `arises-under` (out) is bounded `one`, and this instance links to 2 by it, each a `agreement` node: `.yidam/corpus/agreement/arts-grant-2026.yml`, `.yidam/corpus/agreement/studio-lease-2023.yml`

not in the baseline — introduced by this change:
  [edge-cardinality-exceeded] .yidam/corpus/obligation/lease-renewal-notice.yml

run `yidam lint --bless` to record the current state as the new baseline.
Error: lint: 1 introduced, 0 expired, 0 stale
```

`edge-cardinality-exceeded` names the relationship, the bound and the two nodes. A relationship
bound `one` that gets fewer reads as a `Warn`, `edge-cardinality-unmet`; more reads as this.

<!-- transcript-setup -->
```sh
git checkout -- .
```

**Let a renewal overlap its lease.** Pull the renewal's start back two months:

<!-- transcript-setup -->
```sh
perl -pi -e 's/effective: 2026-04-01/effective: 2026-02-01/' .yidam/corpus/agreement/studio-lease-renewal-2026.yml
```

```console
$ yidam lint

ERROR [interval-overlap] More holders of one target at once than it seats, or an interval ending before it starts — 1 finding(s)
  .yidam/corpus/agreement/studio-lease-renewal-2026.yml: overlaps `.yidam/corpus/agreement/studio-lease-2023.yml` over `with` `.yidam/corpus/party/halvorsen-property.yml`, from 2026-02-01 to 2026-04-01

not in the baseline — introduced by this change:
  [interval-overlap] .yidam/corpus/agreement/studio-lease-renewal-2026.yml

run `yidam lint --bless` to record the current state as the new baseline.
Error: lint: 1 introduced, 0 expired, 0 stale
```

`interval-overlap` says which two agreements, over which counterparty, and for what days. The
register had one landlord in force twice from February.

<!-- transcript-setup -->
```sh
git checkout -- .
```

## The question a folder cannot answer

*Which duties fall due by the end of the year, under which agreement, and in what words?*

A spreadsheet can filter a column. It cannot say which agreement the row rests on without a
second column somebody keeps, and it cannot say the row is still the contract's words. Here
`due` is a date, so a query compares it with `<=`. `--select body` prints each matching node's
file, which holds the date, the quoted clause and the `arises-under` link to its agreement:

```console
$ yidam query 'obligation[due<=2026-12-31]' --select body
3 result(s)
    body=class: obligation
label: Interim report to the arts board
description: |
  Falls due on the date the clause names. [verified]
properties:
  due: 2026-09-30
  clause:
    - of: arts-grant-2026
      span: "no later than 30 September 2026"
  claim_tag: verified
links:
  - target: ../obligation.ont.yml
    relationship: instance-of
  - target: ../agreement/arts-grant-2026.yml
    relationship: arises-under

    body=class: obligation
label: Notice to renew the lease
description: |
  Falls due on the date the clause names. The 2023 lease was renewed, so this one is discharged in fact; the register keeps it because it is what the renewal rests on. [verified]
properties:
  due: 2025-12-31
  clause:
    - of: studio-lease-2023
      span: "written notice of renewal to the Landlord not later than 31 December 2025"
  claim_tag: verified
links:
  - target: ../obligation.ont.yml
    relationship: instance-of
  - target: ../agreement/studio-lease-2023.yml
    relationship: arises-under

    body=class: obligation
label: Print price review
description: |
  Falls due on the date the clause names. [verified]
properties:
  due: 2026-12-01
  clause:
    - of: print-services-2025
      span: "reviewed in writing on or before 1 December 2026"
  claim_tag: verified
links:
  - target: ../obligation.ont.yml
    relationship: instance-of
  - target: ../agreement/print-services-2025.yml
    relationship: arises-under

1 step(s), 0 edge(s) walked, 6 of 13 node(s) read, ~371 token(s)
```

That is one command, and each file pairs its date and clause with its agreement. A query cannot print the
two ends of a hop side by side: `obligation[due<=2026-12-31] -arises-under-> agreement` returns
the three agreements and does not say which obligation arose under which. The clause alone can
be selected by name. `--select properties.clause` prints each entry, its `of` and its `span`.

The literal is chosen, and it is a literal for a reason: a query transcript has to give the
same answer every time it is re-run, and "the next ninety days" does not. The relative window
exists — it is a `[[due.dates]]` clock in the corpus config, which reads today's date — and it
is the right tool for a register somebody reads every Monday. It is not on this page because
its output would differ on the day you read it.

## What this example does not show

**It does not run the due-date clock.** `[[due.dates]]` is declared by a corpus and reads
today's date; its output depends on the day, so no transcript here could stay true. The query
above uses a literal on purpose.

**It does not model amounts, notice periods or conditions.** An obligation here is a date and
a clause. "Pay within thirty days of an invoice" has no single date and a real register would
need something this one does not have.

**It does not say a duty was discharged.** The 2025 renewal notice is in the register, and
nothing in it says the notice was sent. Discharge is an event, not a property of the contract,
and a corpus of what the contracts say would be the wrong place to guess at it.

**Its vault is a directory.** `file:vault` suits an example whose agreements are invented. A
real contracts office would use a store with an access policy, and would not commit the bytes.

**Two of its dates are counted and one is open.** The final grant report counts thirty days
from the end of the period, which is an inference, and the next lease notice counts six months
back from the end of the term. "Six months" is not defined by the clause, so that node is
`[open]` and says what each reading gives; the register holds the first and does not choose.

**Nothing here is real.** Invented parties, invented agreements, real conventions. See the
corpus README.
