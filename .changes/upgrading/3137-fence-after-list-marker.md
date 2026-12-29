### A code fence may follow a list marker

**Nothing to do (#3137).** It matters only where a code block sits in a list item.

A fence can open on the line of the list marker, as in `- ` and then three backticks. That line was
not read as a fence. So the example was read as prose, and a marker in it was counted as a claim.
The closing line was then read as an opening one. Everything after it was hidden, to the next fence
or the end of the text.

`claims`, `status`, `regen`, the link checks, `rename` and the published page now read such a block
as Markdown does. The SDKs for Rust, Python and TypeScript do too.

A block in a list item also ends with the item when nothing closes it. It used to run on.

**What to look for.** A claim count can change in either direction. Claims after such an example
appear for the first time, so `lint` can report on them. A claim that was only shown goes away.
Check that a closing fence in a list item is indented as far as the item's text. One that is
indented less ends the item and opens a new block, on the page and here.
