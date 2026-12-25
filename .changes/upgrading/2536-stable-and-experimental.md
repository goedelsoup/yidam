### A name can now be marked experimental or deprecated

**Two things are experimental in this release, and nothing is deprecated (#2536, #2765).** They are
every key of a dispatch declaration (`.yidam/sangha/dispatch/<name>.toml`), and `scopes_supported` in
the file that `serve --oauth` names. Both work as before, and setting one prints nothing. A later
minor release may change or remove either, with a note here.

Each command, flag, config key
and environment variable is `stable` unless the CLI reference lists it as `experimental`. A config key
is a key of any file on the reference's list, such as `config.toml`, `tonpa.toml` or a `role.toml`.
The reference also lists the kinds of file whose keys have no tier, such as class files and decision
records.

After `cli/v1.0.0`, a stable name leaves only at a major release. One release before that ships it as
deprecated. An experimental name may change or leave in any minor release. No name leaves in a patch.

Using a deprecated name prints one line on stderr. It names the replacement, and the release the name
leaves in. The name stays until that release. A stable name that is to become experimental at a major
release prints a line of its own.

`yidam gates run` can repeat either line for a variable or a config key, once for each gate. A script
that treats any stderr output as a failure will see it. The rules are in [the CLI reference](cli-reference.md#stability).
