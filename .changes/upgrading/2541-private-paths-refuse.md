### A corpus that declares a private path can no longer be exported or served to others

**This breaks a corpus that lists a path in `.yidam/private-paths` and publishes today (#2541).**
Before, only `yidam vault push` and the release workflow read that file. `yidam export` wrote the
private text into its output and exited 0.

These commands now refuse when a declared path covers part of what they read. Each refusal names the
path, and nothing is written:

- `yidam export`, in every format, and `yidam bundle`
- `yidam index push`, with `--dry-run` too
- `yidam serve --mcp --http` on any address off loopback, or with `--oauth`
- `yidam cluster pin`, `step`, `gather` and `land`, for any declared path that git tracks

**An export for your own use refuses too**, such as a local SQLite file. There is no flag to
override it.

**What to do.** Keep two repositories, and have the private one depend on the public one. Publish
from the public one. See [Two audiences are two repositories](sharing-derivations.md#two-audiences-are-two-repositories).
If a path no longer needs protecting, remove its line.

**Check the file itself.** These commands also refuse a line they cannot apply, such as `../x`,
`/x`, `x/*` or `x # why`. Write one path per line, relative to the repository root.

A corpus with no `.yidam/private-paths`, or an empty one, sees no change. Neither does one whose
declared paths hold nothing yet. `yidam serve` over stdio or on loopback still answers in full.
`yidam vault push` and the release gate read it more strictly too (#2666).

A bundle you published earlier is not recalled. If one was exported from such a corpus, it carries
the private text.
