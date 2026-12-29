### A relative link in prose opens its entry on the exported page

**Export again to pick this up (#2659).** `yidam export --format web` showed a relative link in a
node or a catalog entry as raw Markdown. A citation read as
`[A manual](../../catalog/a-manual.md)`, path and all.

The link now opens that catalog entry or node on the page. A link to a file the page does not hold
shows only its words. That covers class files, computed results and anything outside the corpus. The
file as written, at the foot of each entry, still has the path.

Links to other hosts and claim tags are drawn as before. The command and its flags are unchanged.
