### A rename or a migration updates your question set

**A node's new id now reaches `.yidam/bench/questions.yml` (#2670).** Before, `yidam rename` left the
old id there. So did `yidam migrate class`, `split` and `merge`. `yidam lint` then failed on every
question that cited the node.

Each of them now rewrites the id under `cites` and `also`. Nothing else in the file changes. The plan
lists these edits and counts them, so preview with `--dry-run`.

A question set that cannot be read is left alone and named. A citation the command cannot edit in
place refuses the command, and nothing is written.

A question that an earlier rename left behind is not repaired. `yidam lint` names each one.
