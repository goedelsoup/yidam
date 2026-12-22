---
name: read-the-contract-before-the-register
description: How to add an obligation without making the register a second, drifting copy of the contract.
status: built
---

# Reading the contract before the register

An obligation node is the register's claim about a signed document. Every step below exists so
that the claim stays checkable.

## 1. Catalog the signed document first

An obligation `arises-under` an agreement and quotes a clause of its catalog entry. Neither can
be written before the entry and its artifact exist. `yidam vault pull` puts the bytes where
the lint can read them; until it has, every quotation reads as unchecked and none as checked.

## 2. Copy the words; do not type them

The `clause` is a span of the document. Copy it out of the artifact. When `quotation-span-drift`
fires, read the document again and copy again. Editing the span until the check goes quiet
makes the register say what you meant and not what was signed.

## 3. Set `due` from the clause, and say when you counted

Where the clause names a date, `due` is that date and the node is `[verified]`. Where it counts
from another date, `due` is the count and the node is `[inference]`. Where the count depends on
a word the clause does not define — "six months" — the node is `[open]` and says what each
reading gives.

## 4. A renewal is an agreement, not an edit

The renewed lease is a second node beginning the day the first expires. Retiming the old node
would erase the years it covered, and the interval check is what makes an overlap an error
instead of a convention.

## 5. Do not record that a duty was done

See `decisions/an-obligation-has-no-status`. Ask by date, and ask again.
