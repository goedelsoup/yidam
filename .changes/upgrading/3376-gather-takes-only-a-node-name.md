### `gather` refuses a name such as `a--b`

The name of a gather is part of the name of each file it writes. `yidam gather` took names that a node
cannot have, such as `a--b` and `a-`, and `yidam lint` then refused the files. A gather's name is now
lowercase letters and digits, with single hyphens between them. Any other name is refused before a
peer is asked. `yidam cluster workflow` leaves such a gather out, and now warns that it did.

This lists the gathers that need a new name. It prints nothing where there is none:

```sh
git ls-files .yidam/gathers | grep -vE '/[a-z0-9]+(-[a-z0-9]+)*\.toml$'
```

**To rename one**, first merge or delete its open `propose/gather/*` branches. Choose a name that no
other gather has. These steps give `a--b` the name `a-b`. They keep every answer, and every link to one.
Run them in one shell, at the top of the repository:

```sh
old=a--b new=a-b
git mv .yidam/gathers/$old.toml .yidam/gathers/$new.toml
sed -n 's/^- path: //p' .yidam/runs/gather/$old/*.yml | sort -u | while read -r file; do
  test -f "$file" || continue
  node=${file#.yidam/corpus/} name=${file##*/}
  to=${node%/*}/gather-$new${name#gather-$old}
  yidam rename "$node" "$to"
  perl -pi -e "s/yidam gather \Q$old\E/yidam gather $new/" ".yidam/corpus/$to"
done
git mv .yidam/runs/gather/$old .yidam/runs/gather/$new
perl -pi -e "s{(gathers?[/-])\Q$old\E}{\${1}$new}g" .yidam/runs/gather/$new/*.yml
git add -A .yidam
git commit -m "migrate: the gather $old is now $new"
```

The gather now leaves each of these files alone, because its name in them changed. So remove the ones
that hold nothing of yours, and the gather writes them again. This lists the ones that still ask:

```sh
git grep -lE "^label: ['\"]?\? " -- '.yidam/corpus/*/gather-a-b*.yml'
```

Leave the files of another gather, such as `a-b-c`, which the list can hold too. Remove yours with
`git rm`, and commit. Then run `yidam gather a-b`, and merge what it proposes.

Run `yidam lint` last. It names any older file that still has the old name, which `yidam rename` can
move too. Where your lint baseline lists the old files, run `yidam lint --bless`. A cluster that runs
the gather needs its manifest again, from `yidam cluster workflow`.
