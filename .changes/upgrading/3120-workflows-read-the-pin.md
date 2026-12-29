### The CI workflows read `.yidam.toml` with a comment or CRLF line endings

**Nothing to do, unless you edit `.yidam.toml` by hand or check it out with CRLF (#3120).**

`ci.yml`, `index.yml` and `release.yml` read `commit` and `origin` out of that file. They kept what
followed the closing quote. So `commit = "a1" # note` gave `a1 # note`, and a CRLF file gave a
carriage return at the end. No checkout finds either commit. The tasks in `mise.yidam.toml` already
read both forms, and the workflows now read them the same way.

**What to do.** `mise run yidam-vendor-update` rewrites the marked region of `ci.yml`. It does not
touch the other two files. In `index.yml` and `release.yml`, change each of these reads yourself:

```sh
commit=$(sed -n 's/^ *commit *= *"\([^"]*\)".*/\1/p' .yidam.toml)
origin=$(sed -n 's/^ *origin *= *"\([^"]*\)".*/\1/p' .yidam.toml)
```
