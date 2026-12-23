### `yidam cycle settle` records an act a round tried, kept or undone

**An undone round no longer leaves no trace (#2421).** `yidam cycle settle` records one act, what it
did to the gates, and why. `yidam cycle acts` lists them. The plugin's `running-a-round` skill now
calls both.

**The record is a branch named `yidam/acts`.** It appears the first time an act is settled. It shares
no history with yours, and no report counts it.

**Nothing pushes it.** Run `git push origin yidam/acts` to keep it past the checkout.
[The reference](cli-reference.md#the-ledger-keeps-what-a-round-tried) says what is stored, and how
two machines' ledgers join.

**A branch named exactly `yidam` blocks it.** Git cannot hold both names. Rename yours first.
