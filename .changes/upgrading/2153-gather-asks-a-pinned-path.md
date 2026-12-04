### gather asks a pinned path dependency

**`yidam gather` asks a path dependency pinned with `rev` instead of refusing it (#2153).**

It reads the copy under `.yidam/tonpa/<name>/` and cites the commit the lock pins.
A copy that no longer matches its lock entry is refused, naming `yidam tonpa install`.
A path dependency with no `rev` is still refused, as a working tree has no commit to cite.
A cluster gather refuses a pinned path, because an asker has no bundle to fetch for it.
