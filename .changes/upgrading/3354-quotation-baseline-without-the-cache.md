### The baseline keeps a quotation finding that this machine cannot check

`quotation-span-drift` needs the quoted document in the vault cache. A CI runner often has none.
There `yidam lint` called the baseline entry of such a finding stale and failed. The advice it
printed, `yidam lint --bless`, deleted the entry. `yidam propose` drafted a `close:` for the same reason.

All three now leave the entry or the question as it stands. `yidam lint` prints how many entries
it kept without comparing them. An entry whose quotation left the node is still stale.

**If the old advice already deleted an entry**, a machine that holds the document reports the finding
as introduced. Find the commit that removed the entry:

```sh
git log -p -- .yidam/lint-baseline.yml
```

Copy the removed lines back under `violations:`, with the entry's `since` and `note`. Where the file
says `violations: {}`, delete the `{}`. Then run `yidam vault pull` and `yidam lint`. Running `yidam lint --bless` there also accepts the finding, but it
restarts the clock that `expire_after` reads and loses the note.

Upgrade the pinned `yidam` before you bless again. An older one still deletes the entry.

**A quotation with no `sha256:` survives a re-fetch that changed no text.** When `yidam catalog fetch`
records such bytes, it names the earlier record in `same_text_as:`. The quotation was then an
error, `quotation-unresolved`. It is now read from the first record. You can remove a pin that you
added only for that error, or leave it.
