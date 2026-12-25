### A name can now be marked experimental or deprecated

**Nothing is marked in this release, so nothing changes yet (#2536).** Each command, flag, config key
and environment variable is `stable` unless the CLI reference lists it as `experimental`. A config key
is one of `.yidam/config.toml`, a binding or a collation. The keys of other files have no tier yet.

After `cli/v1.0.0`, a stable name leaves only at a major release. One release before that ships it as
deprecated. An experimental name may change or leave in any minor release. No name leaves in a patch.

Using a deprecated name prints one line on stderr. It names the replacement, and the release the name
leaves in. The name stays until that release. A stable name that is to become experimental at a major
release prints a line of its own.

`yidam gates run` can repeat either line for a variable or a config key, once for each gate. A script
that treats any stderr output as a failure will see it. The rules are in [the CLI reference](cli-reference.md#stability).
