### Text staged beside a REGEN block is no longer merged as a refresh

**`yidam phase settle --merge` now checks what is staged, not only which files are (#2843).** It took
any staged change to a file that holds a REGEN block for a refreshed block. So your own unfinished
text could land on the baseline, in a merge authored by `yidam phase`.

`--merge` now accepts a staged file only where it is exactly what `yidam regen` writes from the
commit. It refuses anything else, names the file and moves no ref.

**Untracked files count too.** A block can read an untracked node, and then it holds a count the
commit does not. `settle` now names such files in `regen.dirty` and refreshes nothing.

**What to do.** Commit your text on the phase branch, or unstage it, and settle again.

In `yidam phase settle --format json`, `regen.staged` leaves such a file out. The refusal now reads
*the checkout differs from HEAD, by more than refreshed REGEN blocks*.

**To check past merges.** This prints what each merge by `yidam phase` holds that its phase did not.
Look for text outside a REGEN block that is not a generated `.agents/skills/` entry. Somebody staged
it by hand:

```sh
git log --merges --author='^yidam phase ' --format=%H | while read -r m; do
  echo "merge $m"
  git --no-pager diff "$m^2" "$m"
done
```
