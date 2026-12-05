### `intersect run` checks a dependency subject against its lock

**`yidam intersect run` now holds a dependency subject to `tonpa.lock`, as it holds a layer (#2285).**
Before this release, it read the installed subject copy as it stood.
The report still named the locked pin.

**What changes for you: a run over an edited or uninstalled subject now refuses.**
The message names the subject.
Run `yidam tonpa install` to restore the copy the lock pins.
A live path subject is still read in place and reported `unpinned`.
