### The scaffold's `.gitignore` now ignores `.yidam/embeddings/`

**`yidam embed` writes one record per node and per catalog source, and `git add -A` would have staged them all (#2066).**

`sadhana/root/gitignore` already ignored `.yidam/index/`, the other half of the same build.
It now ignores `.yidam/embeddings/` too.

**What changes for you: a re-vendor does not carry `.gitignore`, so add the line yourself.**
Add `.yidam/embeddings/` to your repository's `.gitignore`.
New derivations get it from the scaffold.
Nothing in `.yidam/embeddings/` was ever meant to be committed, so if you already committed it, `git rm -r --cached .yidam/embeddings/`.
