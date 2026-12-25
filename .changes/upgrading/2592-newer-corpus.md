### An older binary says when a corpus is too new for it

**An unknown key now names its cause where the pin explains it (#2592).** Each release may add a key to
`.yidam/config.toml`, `.yidam/tonpa.toml` or a `role.toml`. An older binary refuses such a file. Where
the `release` in `.yidam.toml` is newer than the binary, the error now opens with one line. That line
names the release to install. The key and its line follow, as before. A mistyped key is refused the
same way. If the file is still refused after the install, check the spelling of the
key and its value.

`yidam doctor` has a new row, `release`, for the same comparison. It warns where the pin is newer. So
`yidam doctor --strict` can fail in a job that runs an older binary than the repository pins.

An MCP refusal from `cycle`, `propose` or `doubt` now carries the whole cause, not its first line.
Each code is unchanged.

A pin that is absent, `unreleased`, or no newer than the binary changes nothing. Binaries released
before this one keep the plain error. See [Versioning](versioning.md#how-a-derived-repo-adopts-a-newer-one).

The upgrade floor for 1.x is now written down. It is `cli/v0.15.0`, and it may rise only at a major.
