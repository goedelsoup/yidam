### `intersect --land` keeps a record that a later yidam landed

An older yidam replaced `.yidam/runs/intersect/<name>/record.json` without reading its format.

`yidam intersect run --land` and `yidam intersect collate --land` now stop with exit code 2 where the
record is in a later format. Nothing is evaluated or committed. A cluster step stops in the same way.
So does `yidam cluster land`, where such a record reached the branch after the step ran.

Each message gives the format found and the format this release reads. It also names the release to
install, where `.yidam.toml` names a later one. Without `--land`, both commands run as before.

You have nothing to change. The record format is still 1.
