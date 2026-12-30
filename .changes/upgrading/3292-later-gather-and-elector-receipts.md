### `gather` and `dispatch` keep a receipt that a later yidam wrote

Both commands write receipts onto a `propose/*` branch. Neither checked the format of the receipt it
replaced. Merging the proposal could then drop what a later yidam had recorded.

- **`yidam gather` stops** with exit code 2 before it asks a peer, and proposes nothing. So do
  `yidam cluster survey` and `yidam cluster gather`.
- **`yidam dispatch` refuses the seat** before its elector runs. The other seats still go ahead, and
  the command fails as it does for any refused seat.

`--force` does not change either. `--dry-run` still asks and runs, because it writes no receipt. Each
message gives the format found and the format this release reads. It also names the release to
install, where `.yidam.toml` names a later one.

The lint check `elector-receipt-disagrees` reports a later receipt as not compared with its row.

You have nothing to change. The receipt format is still 3.
