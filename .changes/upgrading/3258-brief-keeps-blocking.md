### A cut session brief still says what is blocking

**This affects anyone who reads `yidam cycle --brief`, or the brief a session opens with (#3258).**
A brief past its budget lost its `blocking` and `in flight` lines first. It could also lose them
when the whole brief would have fit.

A brief that fits is now printed whole. One that does not still keeps both lines. The `owed`,
`blocking` and `in flight` headings now give a count, as `blocking: 7`.

The brief also says why the manifest's steps were not read. Where the brief would not fit, that
reason is cut to one line ending in `…`.

**What to do.** Nothing, unless a script matches those headings. Read `yidam cycle --format json`
there instead.
