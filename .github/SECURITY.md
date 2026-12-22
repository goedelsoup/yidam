# Security policy

## Reporting a vulnerability

Report it privately through GitHub: open the repository's **Security** tab and choose
**Report a vulnerability**. That is the only channel. Please do not open a public issue for a
vulnerability, and do not put one in a pull request.

This covers the `yidam` binary, its install channels (the install script, Homebrew, mise,
cargo-binstall, the Claude Desktop bundle and the Claude Code plugin), and the workflows that
publish them.

## Supported versions

The latest `cli/v*` release. A fix lands there; earlier releases are not patched.

## What the binary may be given

The [threat model](../docs/threat-model.md) says whose input the binary trusts and what it
promises about the rest. A way to break one of those promises is a vulnerability. So is a crash,
a hang or unbounded memory in a parser that page names, or a way past a limit it states.
