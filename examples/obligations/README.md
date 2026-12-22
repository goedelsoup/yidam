# obligations

*A worked yidam corpus: what a small organisation owes under the agreements it has signed, with
the words of each clause checked against the signed document.*

Thirteen instances across three classes, four catalogued agreements whose bytes ship in the
repository, two decision records and one skill — and the four checks this example exists to show: a
**quotation** property, an **interval** class, an **edge cardinality** and a **date compared
by order**. The walkthrough is
[`docs/walkthroughs/obligations-register.md`](../../docs/walkthroughs/obligations-register.md).

## The domain, in one paragraph

An organisation signs a lease, a grant agreement and a printing contract, and each one carries
a handful of duties that fall due on a date: a notice, a certificate, a report. The signed
documents are the only authority for what is owed, and a register of them is a second copy of
the words. The failure is not that the register is missing; it is that somebody retypes a
clause, gets a date wrong, and the register and the contract now disagree with nothing to say
so. The register here holds each clause as a quotation of the signed text, so retyping one is
an error the lint reports.

## What is illustrative and what is real

The **conventions** are real: a lease with a term, a renewal clause and a yearly insurance
certificate; a grant with an interim report on a named date and a final report counted from the
end of the grant period; a supply agreement with a price review. A renewal is a second signed
document and not an edit to the first.

The **parties, agreements and dates are not**. There is no Halvorsen Property Company, no
Calder County Arts Board and no Brightline Print, and the four agreements are short texts
written for this example. That is why their bytes can be committed.

## The shape of it

```text
.yidam/
  corpus/
    party.ont.yml   agreement.ont.yml   obligation.ont.yml
    party/          agreement/          obligation/
      halvorsen-…     studio-lease-2023     lease-renewal-notice
      calder-…        studio-lease-…-2026   lease-insurance-certificate
      brightline-…    arts-grant-2026       lease-further-renewal-notice
                      print-services-2025   grant-interim-report
                                            grant-final-report
                                            print-price-review
  catalog/          the four signed agreements, one entry each
  decisions/a-clause-is-not-a-class.yml   an-obligation-has-no-status.yml
  skills/read-the-contract-before-the-register.md
  config.toml       the one vault: in this repository, for the contracts office
vault/              the bytes of the four agreements, by content address
```

## What each piece is here to demonstrate

**A quotation, checked against bytes.** `obligation.clause` is `type: quotation`. Its value
names a catalog entry and the words, and `yidam lint` reads the artifact and finds them. The
bytes are in `vault/`, which `[vault.default] url = "file:vault"` names; `yidam vault pull`
puts them in this machine's cache, and until it has run each quotation reads as unchecked.

**An interval that cannot overlap.** `agreement` declares `effective` and `expires` and is
`exclusive_over: with`: one counterparty, one agreement in force at a time. The renewal begins
the day the first lease expires and that is fine, because the end of an interval is exclusive.

**A cardinality of exactly one.** An obligation `arises-under` one agreement. Linking it to
two is an error, because the question "which document says so" would have two answers.

**A date compared by order.** `due` is `type: date`, and `yidam query` compares it with `<=`.

**The class that was rejected.**
[`decisions/a-clause-is-not-a-class.yml`](.yidam/decisions/a-clause-is-not-a-class.yml). A
clause node would be a second copy of words the catalog already holds, with nothing to say it
is a copy.

**A field that was refused.**
[`decisions/an-obligation-has-no-status.yml`](.yidam/decisions/an-obligation-has-no-status.yml).
A contract says what is owed, not that it was met, and `overdue` is a function of today's date
stored as a value. Ask by date each time.

**An open question.** `lease-further-renewal-notice` is `[open]`: the clause says "six months"
and does not say which kind.
