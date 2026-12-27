### A bad percent-escape in a vault url is refused with a message

**A `file:` vault url with a cut-off escape before a character such as `é` no longer panics (#2824).**
`file:%aé` stopped `yidam doctor`. It is now refused, as `file:%zz` was, and the message quotes the
escape.

**An escape is two hex digits, and a sign is not one.** `%+1` was read as the byte 1. A vault url or
a release redirect that holds it is now refused. A `#row=` citation keeps it as written.

**What to do.** Nothing, unless a vault url holds a bare `%`. Write that as `%25`.
