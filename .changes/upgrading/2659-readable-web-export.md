### An exported web page shows each node's text, and now publishes the catalog

**`yidam export --format web` now writes every `.yidam/catalog/` entry into `index.html` (#2659).**
Before, the page cited sources it did not carry. **If a catalog entry holds something you would not
publish, take it out before you export the page again.** `bundle.yiz` has not changed and still
carries no catalog entry.

The page itself showed `|` where a node's description belonged, and no properties. It now shows both. It
names each link's relationship, lists the corpus before a search and gives every node an address such as
`#concept/low-flow`. The one-hop star is replaced by a list of links.

**A page with a vector index no longer downloads a model as it opens.** Search matches words until the
reader presses "Search by meaning".

`index.html` now holds the corpus and opens from disk. The page no longer accepts a bundle dropped onto it.

Export again to get the new page. One exported earlier does not change.
