### The `legislation-uk` source pack, and a pack's licence

**The template ships `legislation-uk` 0.1.0, for UK Acts and statutory instruments (#1682).**
`legislation:` reads an Act or instrument in its latest revised text, such as `legislation:ukpga/2018/12/section/1`.
`legislation-at:` reads the same text as it stood on a date, or `@enacted` or `@made`.
EU-derived types such as `eur` are refused. Acts cited by regnal year are not addressed.
See [Source packs](source-packs.md).

**It needs a contact, and waits five seconds between requests.**
Set `YIDAM_CONTACT`. No key is needed.

**A pack may state its publisher's licence in a `[licence]` table.**
`source list` shows the licence, its attribution and its exclusions. Its JSON gives them as `licence`.
A pack without the table loads as before, and its `licence` is `null`.
An older `yidam` refuses a pack that has the table, so upgrade before vendoring one.

**What changes for you: nothing, until you pin it.**
Add `legislation-uk@^0.1` under `prelude_sources`, then run `mise run yidam-vendor-update`.
