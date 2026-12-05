### The `act` tier asks for a git committer, not an author

**`serve --mcp` now reads the committer when it decides whether to declare `act` (#2202).**
Before this release it read the author, which no `act` tool uses.
Each tool names itself as the author, and git supplies the committer.

**What changes for you: nothing, where `user.name` and `user.email` are set.**
Both identities resolve from those two keys.

It changes where the identity comes from the environment alone, as in CI or a container.
A server given only `GIT_AUTHOR_NAME` and `GIT_AUTHOR_EMAIL` no longer declares `act`.
It declared the tier before, and every `propose` call then failed inside git.
Set `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL` as well.

A server given only the committer pair now declares `act`, and was refused before.
