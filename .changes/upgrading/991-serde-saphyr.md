### yidam reads and writes YAML with a new parser

**The YAML library under yidam is now `serde-saphyr`** (#991).
It is safe Rust, and it replaces `serde_yaml_ng` and the archived C scanner under it.
Its options were measured over 17,935 tracked documents in 20 repositories.
Every document read to the same tree as before.

**What changes for you: files yidam writes may quote differently.**
A string is quoted with `"` where it used to be quoted with `'`.
A string that a YAML 1.1 reader takes for something else is now quoted too.
That covers `yes`, `no`, `on`, `y`, a date such as `2024-01-02`, and `<<`.
Each file reads back as the same values, so a rewritten file is a change of bytes only.
`.yidam/computed/` and similar files change once, the next time they are written.

**A few rare documents read differently:**

- A custom tag such as `!thing` is dropped, and the value under it is read as usual.
- An integer past 64 bits is read as a float. The old parser refused some of these.
- A float past the range of `f64`, such as `1e400`, is infinity. It used to be text.
- A quoted number such as `"7"` reads into a field that wants a number.
  As a property value it is still text, which `property-type` checks.
- A tab that indents a whole document is accepted.
- Nesting deeper than 64 levels is refused. The old parser allowed 128.

No tracked document in those 20 repositories uses any of these.

**Error messages are worded differently.**
A position is written `line 2, column 8` where it was `line 2 column 8`.
A script that matches yidam's YAML errors by their text needs a look.
