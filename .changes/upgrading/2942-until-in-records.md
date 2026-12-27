### A source pack whose `until` path cannot be found in a page is refused

**This affects a corpus whose own source pack pages by `offset` and declares `until`.** The path is
now refused where it goes inside the records, such as `until = "!data/0/more"` with
`items = "data/*"`. So is any `until` with `items = "*"`, and a path that holds a `*`. Such a path
was never found. With a leading `!`, page 1 was then recorded as the whole source, and nothing said so.

Two more are refused for the same reason. One is a path above the records, such as `until = "!data"`
with `items = "data/rows/*"`, which holds the records and is never true. A cursor's `next` may not
name one either. The other is a path with more than one leading `!`.

`yidam source check` reports the pack. `yidam catalog fetch` skips its locations and asks nothing.
No pack the template ships is affected.

**What to do.** Name a value beside the records, such as `until = "!meta/more"`. Where the page holds
none, remove `until`, and declare `limit` and `size`. Then fetch each entry again, since the artifact
it holds may be the first page only.
