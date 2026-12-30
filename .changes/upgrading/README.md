# Staged upgrade notes

Each file here is one upgrade note waiting for its release. See
[Prepare an upgrade note](../../docs/contributing.md#prepare-an-upgrade-note) for what belongs in one.

- Name the file `<issue>-<slug>.md`, such as `1172-pdf-quotation.md`.
- Start it with the note's `### ` heading. Use no `#` or `##` heading inside it.
  - An example of one in a code block is fine. Close every code block.
- Keep every sentence within 20 words. `docs/upgrading.md` is a Tier 1 page.
- List each public name that leaves in a paragraph that starts `Removed:`. Put it in backticks, as
  `yidam/cli/surface/removals.toml` writes it.
  - Put `yidam` before a command or a flag: `yidam catalog fetch`.
  - Say which file a key is in, by its section in that ledger: config key `vaults.*.url`.
  - Say what to use instead after the list. A name there does not count as removed.
  - Say that a report path is one: report field `status: index_present`.
- List each stable name that became experimental in the same way, after `Now experimental:`.
- Write a relative link as it will read from `docs/upgrading.md`, such as `(cli-reference.md)`.

Do not edit `docs/upgrading.md` to add a note. Every note written there landed on one line, so
two open pull requests always conflicted.

When a release is cut, `mise run file-upgrade-notes <tag>` moves every file here under
`## <tag>`. `release.sh` refuses the tag while a note is still here.
An `sdk/rust` tag is the exception: the notes wait for the next `cli` tag.

The same task moves the oldest releases on that page to the page for their range. Those pages sit
beside it in `docs/`, so a relative link in a note keeps working.
