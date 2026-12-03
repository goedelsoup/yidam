### propose and cycle stop on a file lint refuses

**`yidam propose` and `yidam cycle` now exit 1 beside a file `yidam lint` refuses (#2007).**

The files are `.yidam/tonpa.toml`, `.yidam/tonpa/tonpa.lock` and `.yidam/authorship.yml`.
Both commands run lint's checks, and the checks read a file that does not load as empty.
Before, `propose` exited 0 beside a `tonpa.toml` or `tonpa.lock` that did not load.
It drafted a proposal saying a cited dependency "is not installed".
`cycle` exited 0 and listed the same citation as blocked.
Now both print the error `lint` prints, naming the file and the line in it.
The `propose` and `cycle` tools of `yidam serve --mcp` return it as an error.
`yidam hook session-start` prints no brief beside such a file.
`yidam due` still answers beside the lock and `authorship.yml`.
A `tonpa.toml` that does not load stops it too (#2009).
A missing file is not an error, as before.

**What changes for you: fix the line the error names, then run the command again.**
