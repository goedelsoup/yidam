### `source import` drafts catalog entries from a bibliography

**`yidam source import <file>` reads BibTeX or CSL-JSON (#1675).**

Each record becomes a draft catalog entry, written `obtained: false`.
A record's DOI is resolved through the pack that declares `doi`.
No publisher is asked, and no request is made.
The entries are committed on a `propose/import/…` branch, not the checkout.
Review the branch, then merge it.
Each refused record is named, with its reason, and the exit is nonzero.
Nothing changes for a corpus that does not run it.
