### Two dependency names may not differ only in letter case

**`yidam tonpa add` refuses a dependency name that differs from a declared one only in letter case (#1994).**

On a disk that folds letter case, `up` and `Up` are one directory, `.yidam/tonpa/up/`.
Before, `tonpa remove` of either deleted the copy the other still declared.
Names are now compared in Unicode lowercase, segment by segment, on every platform.
So `a` beside `A/b` is refused as one name inside the other.
`Org/x` beside `org/y` is still allowed: they are two directories under one parent.
Unicode lowercase approximates a disk's folding rule.
Unicode normalization (NFC/NFD) is not compared.
`add` refuses before it fetches or writes anything, and checks `tonpa.lock` as well as `tonpa.toml`.

**What changes for you: `up` beside `Up` is now refused, even on a case-sensitive disk.**
On a case-sensitive disk the pair worked before.
A `tonpa.toml` or `tonpa.lock` that holds such a pair is now an error where it is read.
The error names the file and both names on one line.
Every `tonpa` subcommand that reads the file refuses to run, `tonpa remove` included.
Rename one of the two dependencies by hand in both files.
Then run `yidam tonpa install`.
