### A name can now be marked experimental or deprecated

**Nothing is marked in this release, so nothing changes yet (#2536).** Each command, flag, config key
and environment variable is `stable` unless the CLI reference lists it as `experimental`. A config key
is a key of any file on the reference's list, such as `config.toml`, `tonpa.toml` or a `role.toml`.
The reference also lists the kinds of file whose keys have no tier, such as class files and decision
records.

After `cli/v1.0.0`, a stable name leaves only at a major release. One release before that ships it as
deprecated. An experimental name may change or leave in any minor release.

Using a deprecated name prints one line on stderr. It names the replacement, and the release the name
leaves in. `yidam gates run` can repeat the line for a variable or a config key, once for each gate. A
script that treats any stderr output as a failure will see that line. The rules are in
[the CLI reference](cli-reference.md#stability).
