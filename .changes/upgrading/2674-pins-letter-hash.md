### `migrate pins` reads a commit hash that holds no digit

It used to skip an abbreviated hash made of letters only. It now reads one where this
repository, or a `path` dependency, has that commit. A hex word such as `defaced` is still
passed over. Run `yidam migrate --dry-run pins` again to see any read it missed.
