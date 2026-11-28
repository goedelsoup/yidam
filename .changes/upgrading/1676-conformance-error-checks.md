### The spec asset carries a conformance case for most error-severity checks

**`conformance/cases/` gains 38 cases, one per error-severity check a single commit can fire (#1676).**

Each new case is named for the check it shows.
Its `expected.json` records that check at error.
The case format and `conformance/VERSION` are unchanged, so a runner that reads version 1 reads them all.
A validator that implements a subset of the checks still filters `lint` by `check`.
Ten error-severity checks have no case: they need an elector branch, a second commit, the vault cache or another build.
