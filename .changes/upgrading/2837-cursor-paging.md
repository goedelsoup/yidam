### `catalog fetch` refuses one page of an answer that names a next page

**This affects an entry whose source pages by cursor.** Such a service answers with its first page
and a `Link` header with `rel="next"`. Before, that page was recorded as the whole source. Now it
is refused, nothing is recorded, and the run exits 1. This holds for a `url` location and for a
source pack. An HTML answer is recorded as before, since sites send that header for navigation.

**It also affects a source pack that already pages by `offset`.** A last page that says
`exceededTransferLimit: true` is now refused, where it was recorded before. This happens where `size`
is more than the server returns at once. Take `size = 2000` and a server cap of 1000. Page 1 is
shorter than `size`, so it was taken for the last. Lower `size` to the server's cap, or use
`until = "!exceededTransferLimit"`. Then fetch the entry again.

**What to do for a source that pages by cursor.** Declare `paginate` on the pack's scheme. Then
fetch the entry again. It has two new forms:

```toml
paginate = { link = true, items = "*" }
paginate = { cursor = "after", next = "meta/next_cursor", items = "data/*" }
```

The first follows the `Link` header, on the host that answered. The second sends the value at the
path `next` in the query parameter `cursor`. Cite a `url` location by an identifier instead, since
a `url` is fetched in one request. See [Source packs](source-packs.md#when-a-service-answers-in-pages).

An artifact recorded from such a source before this release may hold its first page only.
