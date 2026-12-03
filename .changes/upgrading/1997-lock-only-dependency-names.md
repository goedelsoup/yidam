### A renamed dependency may not share a directory with its old name

**`yidam tonpa install` and `update` refuse a declared name that shares a directory with a lock-only name (#1997).**

Renaming `a` to `a/b` in `tonpa.toml` by hand left `a` in `tonpa.lock`.
The same held for renaming `up` to `Up`.
Before, `install` and `update` fetched the new name and wrote a lock naming both.
They exited 0, and every `tonpa` subcommand then refused that lock.
Now both compare each declared name with each name only `tonpa.lock` holds.
The rules are those `tonpa add` applies to a new name.
They refuse before anything is fetched or written, and exit 1.
A lock-only name apart from every declared one is kept, as before.
A path dependency's name is compared too, pinned or not.

**What changes for you: the error names both names and both files, and the way out.**
Put the old name back in `tonpa.toml` in place of every new name the error lists.
Run `yidam tonpa remove <old>`.
Then declare the new names again and run `yidam tonpa install`.

One case that worked before is now refused.
An unpinned path dependency `a/b` beside a stale lock entry `a` passed `install` and `verify`.
`install` wrote nothing for it.
Now `install` and `update` exit 1 until the stale entry is dropped by the way out.
`query` and `lint` still read the dependency.

A `tonpa.lock` an earlier build already wrote with such a pair is refused where it is read.
Edit it by hand: delete the `[[package]]` entry for the name `tonpa.toml` no longer declares.
Delete that name's directory under `.yidam/tonpa/`.
Then run `yidam tonpa install`.
