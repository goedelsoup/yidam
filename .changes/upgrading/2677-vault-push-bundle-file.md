### `vault push --bundle` refuses a bundle declared private itself

**A push that worked may now refuse (#2677).** `yidam vault push --bundle` checked the directories
a bundle is built from, and not `.yidam/bundle.yiz`. Declaring only that file now refuses the push,
which sends nothing and exits 1. `yidam policy gate disclose/derived --kind bundle` refuses too,
where the file is there.

`yidam export --format bundle` writes a new bundle and does not send it, so it runs as before.

A bundle you pushed earlier stays in the vault.
